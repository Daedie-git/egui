use criterion::{BatchSize, Criterion, Throughput, criterion_group, criterion_main};
use egui::layers::PaintList;
use egui::{Color32, Context, LayerId, Painter, Pos2, RawInput, Rect, Shape, Vec2};
use std::hint::black_box;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn shapes(count: usize) -> Vec<Shape> {
    (0..count)
        .map(|index| {
            let min = Pos2::new((index % 64) as f32 * 2.0, (index / 64) as f32 * 2.0);
            Shape::rect_filled(
                Rect::from_min_size(min, Vec2::splat(1.0)),
                0.0,
                Color32::WHITE,
            )
        })
        .collect()
}

fn reset_paint_list(ctx: &Context, layer_id: LayerId) {
    ctx.graphics_mut(|graphics| *graphics.entry(layer_id) = PaintList::default());
}

fn painter_submission(c: &mut Criterion) {
    let ctx = Context::default();
    ctx.begin_pass(RawInput::default());
    let layer_id = LayerId::background();
    let clip_rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(1024.0));
    let painter = Painter::new(ctx.clone(), layer_id, clip_rect);

    for count in [32, 256, 4096] {
        let shapes = shapes(count);
        let mut group = c.benchmark_group(format!("painter_submission/{count}"));
        group.throughput(Throughput::Elements(count as u64));

        group.bench_function("repeated_add", |b| {
            b.iter_batched(
                || reset_paint_list(&ctx, layer_id),
                |()| {
                    for shape in &shapes {
                        black_box(painter.add(shape.clone()));
                    }
                },
                BatchSize::SmallInput,
            );
        });

        group.bench_function("extend", |b| {
            b.iter_batched(
                || reset_paint_list(&ctx, layer_id),
                |()| painter.extend(shapes.iter().cloned()),
                BatchSize::SmallInput,
            );
        });

        group.bench_function("batch_add", |b| {
            b.iter_batched(
                || reset_paint_list(&ctx, layer_id),
                |()| {
                    painter.batch(|batch| {
                        for shape in &shapes {
                            black_box(batch.add(shape.clone()));
                        }
                    });
                },
                BatchSize::SmallInput,
            );
        });

        group.bench_function("graphics_mut_paint_list_add", |b| {
            b.iter_batched(
                || reset_paint_list(&ctx, layer_id),
                |()| {
                    ctx.graphics_mut(|graphics| {
                        let paint_list = graphics.entry(layer_id);
                        for shape in &shapes {
                            black_box(paint_list.add(clip_rect, shape.clone()));
                        }
                    });
                },
                BatchSize::SmallInput,
            );
        });

        group.finish();
    }
}

criterion_group!(benches, painter_submission);
criterion_main!(benches);
