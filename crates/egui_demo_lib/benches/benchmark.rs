use core::fmt::Write as _;
use std::hint::black_box;
use std::sync::Arc;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};

use egui::epaint::TextShape;
use egui::load::SizedTexture;
use egui::{
    Area, Atom, AtomKind, AtomLayout, Button, Context, Id, IntoSizedResult, RawInput, RichText,
    SizedAtomKind, TextureId, Ui, UiBuilder, Vec2, ViewportId, ViewportInfo,
};
use egui_demo_lib::LOREM_IPSUM_LONG;
use rand::RngExt as _;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc; // Much faster allocator

/// Each iteration should be called in their own `Ui` with an intentional id clash,
/// to prevent the Context from building a massive map of `WidgetRects` (which would slow the test,
/// causing unreliable results).
fn create_benchmark_ui(ctx: &egui::Context) -> Ui {
    Ui::new(ctx.clone(), Id::new("clashing_id"), UiBuilder::new())
}

fn prelaid_text_atom(galley: Arc<egui::Galley>) -> Atom<'static> {
    Atom::from(AtomKind::closure(move |_, _| IntoSizedResult {
        intrinsic_size: galley.intrinsic_size(),
        sized: SizedAtomKind::Text(galley),
    }))
}

fn viewport_ids(count: usize) -> Vec<ViewportId> {
    assert!(count > 0);
    core::iter::once(ViewportId::ROOT)
        .chain((1..count).map(|index| ViewportId::from_hash_of(("benchmark_viewport", index))))
        .collect()
}

fn viewport_input(viewport_ids: &[ViewportId], viewport_id: ViewportId) -> RawInput {
    RawInput {
        viewport_id,
        viewports: viewport_ids
            .iter()
            .copied()
            .map(|id| (id, ViewportInfo::default()))
            .collect(),
        ..Default::default()
    }
}

fn populate_viewport_memory(viewport_ids: &[ViewportId]) -> Context {
    let ctx = Context::default();
    ctx.set_embed_viewports(false);
    for &viewport_id in viewport_ids {
        let output = ctx.run_ui(viewport_input(viewport_ids, viewport_id), |ui| {
            Area::new(Id::new("viewport_benchmark_area")).show(ui.ctx(), |_| {});
        });
        output.drop_without_applying_deltas();
        assert!(
            !ctx.memory(|memory| memory.areas().visible_layer_ids().is_empty()),
            "the benchmark must populate area memory for every viewport"
        );
    }
    ctx
}

fn retain_viewports_from_root(
    ctx: &Context,
    all_viewports: &[ViewportId],
    retained: &[ViewportId],
) {
    let output = ctx.run_ui(viewport_input(all_viewports, ViewportId::ROOT), |ui| {
        for &viewport_id in &retained[1..] {
            ui.ctx().show_viewport_deferred(
                viewport_id,
                Default::default(),
                |_ui, _viewport_class| {},
            );
        }
    });
    output.drop_without_applying_deltas();
}

fn run_empty_pass(ctx: &Context, input: RawInput) {
    let output = ctx.run_ui(input, |_| {});
    output.drop_without_applying_deltas();
}

pub fn criterion_benchmark(c: &mut Criterion) {
    {
        let ctx = egui::Context::default();
        let mut demo_windows = egui_demo_lib::DemoWindows::default();

        // The most end-to-end benchmark.
        c.bench_function("demo_with_tessellate__realistic", |b| {
            b.iter(|| {
                let mut full_output = ctx.run_ui(RawInput::default(), |ui| {
                    demo_windows.ui(ui);
                });
                ctx.tessellate(full_output.shapes, full_output.pixels_per_point);

                full_output.textures_delta.clear(); // Don't panic on drop with unapplied deltas
            });
        });

        c.bench_function("demo_no_tessellate", |b| {
            b.iter(|| {
                let output = ctx.run_ui(RawInput::default(), |ui| {
                    demo_windows.ui(ui);
                });
                output.drop_without_applying_deltas();
            });
        });

        let full_output = ctx.run_ui(RawInput::default(), |ui| {
            demo_windows.ui(ui);
        });
        c.bench_function("demo_only_tessellate", |b| {
            b.iter(|| ctx.tessellate(full_output.shapes.clone(), full_output.pixels_per_point));
        });
        full_output.drop_without_applying_deltas();
    }

    if false {
        let ctx = egui::Context::default();
        ctx.memory_mut(|m| m.set_everything_is_visible(true)); // give us everything
        let mut demo_windows = egui_demo_lib::DemoWindows::default();
        c.bench_function("demo_full_no_tessellate", |b| {
            b.iter(|| {
                ctx.run_ui(RawInput::default(), |ui| {
                    demo_windows.ui(ui);
                })
            });
        });
    }

    {
        let ctx = egui::Context::default();
        let output = ctx.run_ui(RawInput::default(), |ui| {
            c.bench_function("label &str", |b| {
                b.iter_batched_ref(
                    || create_benchmark_ui(ui),
                    |ui| {
                        ui.label("the quick brown fox jumps over the lazy dog");
                    },
                    BatchSize::LargeInput,
                );
            });
            c.bench_function("label format!", |b| {
                b.iter_batched_ref(
                    || create_benchmark_ui(ui),
                    |ui| {
                        ui.label("the quick brown fox jumps over the lazy dog".to_owned());
                    },
                    BatchSize::LargeInput,
                );
            });
        });
        output.drop_without_applying_deltas();
    }

    {
        let ctx = egui::Context::default();
        let output = ctx.run_ui(RawInput::default(), |ui| {
            let mut group = c.benchmark_group("button");

            // To ensure we have a valid image, let's use the font texture. The size
            // shouldn't be important for this benchmark.
            let image = SizedTexture::new(TextureId::default(), Vec2::splat(16.0));

            group.bench_function("1_button_text", |b| {
                b.iter_batched_ref(
                    || create_benchmark_ui(ui),
                    |ui| {
                        ui.add(Button::new("Hello World"));
                    },
                    BatchSize::LargeInput,
                );
            });
            group.bench_function("2_button_text_image", |b| {
                b.iter_batched_ref(
                    || create_benchmark_ui(ui),
                    |ui| {
                        ui.add(Button::image_and_text(image, "Hello World"));
                    },
                    BatchSize::LargeInput,
                );
            });
            group.bench_function("3_button_text_image_right_text", |b| {
                b.iter_batched_ref(
                    || create_benchmark_ui(ui),
                    |ui| {
                        ui.add(Button::image_and_text(image, "Hello World").right_text("⏵"));
                    },
                    BatchSize::LargeInput,
                );
            });
            group.bench_function("4_button_italic", |b| {
                b.iter_batched_ref(
                    || create_benchmark_ui(ui),
                    |ui| {
                        ui.add(Button::new(RichText::new("Hello World").italics()));
                    },
                    BatchSize::LargeInput,
                );
            });
        });

        output.drop_without_applying_deltas();
    }

    {
        let ctx = Context::default();
        let output = ctx.run_ui(RawInput::default(), |ui| {
            let available_size = Vec2::new(512.0, 64.0);
            let mut group = c.benchmark_group("atom_layout");

            group.bench_function("text_atoms/one", |b| {
                b.iter_batched_ref(
                    || create_benchmark_ui(ui),
                    |ui| black_box(AtomLayout::new("one").measure(ui, available_size)),
                    BatchSize::LargeInput,
                );
            });
            group.bench_function("text_atoms/two", |b| {
                b.iter_batched_ref(
                    || create_benchmark_ui(ui),
                    |ui| black_box(AtomLayout::new(("one", "two")).measure(ui, available_size)),
                    BatchSize::LargeInput,
                );
            });
            group.bench_function("text_atoms/four", |b| {
                b.iter_batched_ref(
                    || create_benchmark_ui(ui),
                    |ui| {
                        black_box(
                            AtomLayout::new(("one", "two", "three", "four"))
                                .measure(ui, available_size),
                        )
                    },
                    BatchSize::LargeInput,
                );
            });

            let galley = ui.painter().layout_no_wrap(
                "prelaid".to_owned(),
                egui::FontId::default(),
                egui::Color32::WHITE,
            );
            group.bench_function("prelaid_galleys/one", |b| {
                b.iter_batched_ref(
                    || create_benchmark_ui(ui),
                    |ui| {
                        black_box(
                            AtomLayout::new(prelaid_text_atom(galley.clone()))
                                .measure(ui, available_size),
                        )
                    },
                    BatchSize::LargeInput,
                );
            });
            group.bench_function("prelaid_galleys/four", |b| {
                b.iter_batched_ref(
                    || create_benchmark_ui(ui),
                    |ui| {
                        black_box(
                            AtomLayout::new((
                                prelaid_text_atom(galley.clone()),
                                prelaid_text_atom(galley.clone()),
                                prelaid_text_atom(galley.clone()),
                                prelaid_text_atom(galley.clone()),
                            ))
                            .measure(ui, available_size),
                        )
                    },
                    BatchSize::LargeInput,
                );
            });
            group.finish();
        });
        output.drop_without_applying_deltas();
    }

    {
        let ctx = egui::Context::default();
        ctx.begin_pass(RawInput::default());

        let painter =
            egui::Painter::new(ctx.clone(), egui::LayerId::background(), ctx.content_rect());

        c.bench_function("Painter::rect", |b| {
            let rect = painter.clip_rect();
            b.iter(|| {
                painter.rect(
                    rect,
                    2.0,
                    egui::Color32::RED,
                    (1.0, egui::Color32::WHITE),
                    egui::StrokeKind::Inside,
                );
            });
        });

        // Don't call `end_pass` to not have to drain the huge paint list
    }

    {
        let mut group = c.benchmark_group("viewport_memory_pruning");

        for count in [1, 32] {
            let viewport_ids = viewport_ids(count);
            let ctx = populate_viewport_memory(&viewport_ids);
            let active_viewport = *viewport_ids.last().expect("viewport list is non-empty");
            group.bench_function(format!("stable/{count}"), |b| {
                b.iter_batched(
                    || viewport_input(&viewport_ids, active_viewport),
                    |input| run_empty_pass(&ctx, input),
                    BatchSize::SmallInput,
                );
            });
        }

        let all_viewports = viewport_ids(32);
        let retained_viewports = all_viewports[..16].to_vec();
        group.bench_function("membership_change/32_to_16", |b| {
            b.iter_batched(
                || {
                    let ctx = populate_viewport_memory(&all_viewports);
                    retain_viewports_from_root(&ctx, &all_viewports, &retained_viewports);
                    let active_viewport = *retained_viewports
                        .last()
                        .expect("retained viewport list is non-empty");
                    let input = viewport_input(&retained_viewports, active_viewport);
                    (ctx, input)
                },
                |(ctx, input)| run_empty_pass(&ctx, input),
                BatchSize::SmallInput,
            );
        });
        group.finish();
    }

    {
        let pixels_per_point = 1.0;
        let wrap_width = 512.0;
        let font_id = egui::FontId::default();
        let text_color = egui::Color32::WHITE;
        let mut fonts =
            egui::epaint::text::Fonts::new(Default::default(), egui::FontDefinitions::default());
        {
            c.bench_function("text_layout_uncached", |b| {
                b.iter(|| {
                    use egui::epaint::text::{LayoutJob, layout};

                    let job = LayoutJob::simple(
                        LOREM_IPSUM_LONG.to_owned(),
                        font_id.clone(),
                        text_color,
                        wrap_width,
                    );
                    layout(&mut fonts.fonts, pixels_per_point, job.into())
                });
            });
        }
        c.bench_function("text_layout_cached", |b| {
            b.iter(|| {
                fonts.with_pixels_per_point(pixels_per_point).layout(
                    LOREM_IPSUM_LONG.to_owned(),
                    font_id.clone(),
                    text_color,
                    wrap_width,
                )
            });
        });

        c.bench_function("text_layout_cached_many_lines_modified", |b| {
            const NUM_LINES: usize = 2_000;

            let mut string = String::new();
            for _ in 0..NUM_LINES {
                for i in 0..30_u8 {
                    #[expect(clippy::unwrap_used)]
                    write!(string, "{i:02X} ").unwrap();
                }
                string.push('\n');
            }

            let mut rng = rand::rng();
            b.iter(|| {
                fonts.begin_pass(egui::epaint::TextOptions::default());

                // Delete a random character, simulating a user making an edit in a long file:
                let mut new_string = string.clone();
                let idx = rng.random_range(0..string.len());
                new_string.remove(idx);

                fonts.with_pixels_per_point(pixels_per_point).layout(
                    new_string,
                    font_id.clone(),
                    text_color,
                    wrap_width,
                );
            });
        });

        let galley = fonts.with_pixels_per_point(pixels_per_point).layout(
            LOREM_IPSUM_LONG.to_owned(),
            font_id,
            text_color,
            wrap_width,
        );
        let font_image_size = fonts.font_image_size();
        let prepared_discs = fonts.texture_atlas().prepared_discs();
        let mut tessellator = egui::epaint::Tessellator::new(
            1.0,
            Default::default(),
            font_image_size,
            prepared_discs,
        );
        let mut mesh = egui::epaint::Mesh::default();
        let text_shape = TextShape::new(egui::Pos2::ZERO, galley, text_color);
        c.bench_function("tessellate_text", |b| {
            b.iter(|| {
                tessellator.tessellate_text(&text_shape, &mut mesh);
                mesh.clear();
            });
        });
    }
}

criterion_group!(benches, criterion_benchmark);
criterion_main!(benches);
