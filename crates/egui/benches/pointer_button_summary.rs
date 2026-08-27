use criterion::{Criterion, criterion_group, criterion_main};
use egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput};
use std::hint::black_box;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn process_input(events: Vec<Event>) -> Context {
    let ctx = Context::default();
    let output = ctx.run_ui(
        RawInput {
            events,
            ..Default::default()
        },
        |_| {},
    );
    output.drop_without_applying_deltas();
    ctx
}

fn query_pointer_button_summary(ctx: &Context) -> [bool; 9] {
    ctx.input(|input| {
        let pointer = &input.pointer;
        [
            pointer.any_pressed(),
            pointer.any_released(),
            pointer.any_click(),
            pointer.button_pressed(PointerButton::Primary),
            pointer.button_released(PointerButton::Primary),
            pointer.button_clicked(PointerButton::Primary),
            pointer.button_double_clicked(PointerButton::Primary),
            pointer.button_triple_clicked(PointerButton::Primary),
            pointer.any_down(),
        ]
    })
}

fn event_heavy_input() -> Vec<Event> {
    let mut events = Vec::with_capacity(258);
    for index in 0..256 {
        events.push(Event::PointerMoved(Pos2::new(index as f32, 10.0)));
    }
    for pressed in [true, false] {
        events.push(Event::PointerButton {
            pos: Pos2::new(255.0, 10.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
        });
    }
    events
}

fn pointer_button_summary(c: &mut Criterion) {
    let mut group = c.benchmark_group("pointer_button_summary");

    let idle = process_input(Vec::new());
    group.bench_function("idle", |b| {
        b.iter(|| black_box(query_pointer_button_summary(&idle)));
    });

    let event_heavy = process_input(event_heavy_input());
    assert_eq!(
        query_pointer_button_summary(&event_heavy),
        [true, true, true, true, true, true, false, false, false]
    );
    group.bench_function("event_heavy_258", |b| {
        b.iter(|| black_box(query_pointer_button_summary(&event_heavy)));
    });
}

criterion_group!(benches, pointer_button_summary);
criterion_main!(benches);
