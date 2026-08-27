# Fury GUI Optimization Experiments

## Baseline and commit structure

All experiments are based on commit `34b39d564`. The benchmark-only baseline is kept separate from production changes. No benchmark result should be attributed to an optimization unless both the baseline and candidate are measured from clean release builds with the same toolchain and host configuration.

Use one commit per experiment after the benchmark baseline:

1. benchmark and methodology baseline;
2. pointer-button summary implementation;
3. atom-layout implementation;
4. painter submission implementation;
5. viewport-memory pruning implementation;
6. tessellation reservation implementation.

Each implementation commit should contain only its production change and any directly required tests. Record measurements before moving to the next commit so experiments can be compared independently against `34b39d564` plus the benchmark baseline. Do not combine experimental implementations in a reported result.

## Methodology

- Build and run benchmarks with `--release` through Criterion.
- Use the same Rust toolchain, CPU governor, power mode, allocator, feature set, and background workload for baseline and candidate runs.
- Run a short smoke invocation before collecting results, then use Criterion's default 100-sample measurement for each side.
- Compare matching Criterion benchmark IDs using saved baselines. Retain Criterion estimates and change statistics rather than reporting only a single timing.
- Treat setup, input construction, state reset, and fixture cloning as fixture work where the benchmark permits; time only the operation named by the benchmark.
- Check fixtures with assertions where practical, especially processed input summaries and populated per-viewport memory.
- Reject a result if warnings, thermal throttling, unrelated worktree changes, or a changed dependency/toolchain could explain it.
- Confirm behavior with focused tests in the implementation commit; benchmarks are not correctness tests.

## Benchmark commands and names

### Pointer-button summaries

```text
cargo bench -p egui --bench pointer_button_summary
```

Criterion IDs:

- `pointer_button_summary/idle`
- `pointer_button_summary/event_heavy_258`

### Atom layout and viewport memory

```text
cargo bench -p egui_demo_lib --bench benchmark -- atom_layout
cargo bench -p egui_demo_lib --bench benchmark -- viewport_memory_pruning
```

Criterion IDs:

- `atom_layout/text_atoms/one`
- `atom_layout/text_atoms/two`
- `atom_layout/text_atoms/four`
- `atom_layout/prelaid_galleys/one`
- `atom_layout/prelaid_galleys/four`
- `viewport_memory_pruning/stable/1`
- `viewport_memory_pruning/stable/32`
- `viewport_memory_pruning/membership_change/32_to_16`

### Painter submission

```text
cargo bench -p egui --bench painter
```

For counts `32`, `256`, and `4096`, Criterion IDs are:

- `painter_submission/<count>/repeated_add`
- `painter_submission/<count>/extend`
- `painter_submission/<count>/batch_add`
- `painter_submission/<count>/graphics_mut_paint_list_add`

### Tessellation reservation

```text
cargo bench -p epaint --bench benchmark -- tessellate_shape_reservation
```

Criterion IDs:

- `tessellate_shape_reservation/homogeneous_simple/32`
- `tessellate_shape_reservation/homogeneous_simple/256`
- `tessellate_shape_reservation/homogeneous_simple/4096`
- `tessellate_shape_reservation/heterogeneous_failed_prepass/32`
- `tessellate_shape_reservation/heterogeneous_failed_prepass/256`

## Experiment 1: pointer-button summaries — accepted

`PointerState` now records five private `u8` masks while committing press and release events. The ordered `pointer_events` vector remains authoritative for interaction processing, while the public pressed/released/clicked queries are constant-time mask tests. Differential tests cover idle, press, single/double/triple click, drag rejection, multiple buttons, clone, and next-pass reset.

Measured with Criterion on CPUs 2-15, 100 samples per case:

| Workload | Event scans | Summary masks | Change |
| --- | ---: | ---: | ---: |
| Idle processed input | 16.423 ns | 12.483 ns | **-24.68%** |
| 258 events, matching button events last | 519.99 ns | 11.987 ns | **-97.71%** |

The optimization removes event-count sensitivity from summary queries and also improves the empty-event path. Criterion reported `p < 0.05` with non-overlapping change intervals for both cases. Retain.

## Experiment 2: one-atom layout specialization — mixed, retained for evaluation

`AtomLayout::measure` now bypasses multi-atom gap, shrink-index, accumulation, and insertion bookkeeping when the layout contains exactly one atom. It deliberately retains `Vec` storage: an attempted `SmallVec<[Atom; 1]>` / `SmallVec<[SizedAtom; 1]>` variant grew `AtomLayout` from 136 to 304 bytes and `SizedAtomLayout` from 112 to 288 bytes, slowed two text atoms by 6.2%, and slowed four prelaid galleys by 21.7%, so that storage change was rejected. A differential unit test compares the specialized and general paths across direction, wrapping, grow, and shrink variants.

Two fresh adjacent A/B pairs were collected in opposite orders on CPUs 2-15, with 100 Criterion samples per case. The one-atom improvement repeated in both orders; very short multi-atom cases were noisier:

| Workload | Candidate change across A/B orders | Assessment |
| --- | ---: | --- |
| One text atom | **-6.4% to -8.3%** | Repeated improvement |
| Two text atoms | -0.2% to +5.3% | Inconclusive/noisy |
| Four text atoms | -1.2% to -0.4% | Approximately neutral |
| One prelaid galley | **-22.4% to -24.6%** | Repeated improvement |
| Four prelaid galleys | +3.2% to +13.8% | Repeated regression |

The direct specialization preserves the original type sizes and strongly improves its intended one-atom workload, but code-layout effects regress the four-prelaid-galley case. Keep this implementation on the experiment branch for upstream evaluation rather than treating it as an unconditional win; do not combine it into a production change without representative application-level atom-count data.

## Experiment 3: scoped Painter submission — accepted

`Painter::batch` now provides a `PainterBatch` scoped to one layer lookup and one `Context` write lock. Its `add`, `extend`, and `set` operations preserve the parent painter's clip rectangle, fade, opacity, no-op behavior, returned `ShapeIdx` values, and submission order. A differential test compares individual and batched output for normal, faded, partially transparent, fully transparent, and zero-opacity painters.

Measured together with Criterion on CPUs 2-15, 100 samples per case:

| Shapes | Repeated `Painter::add` | `Painter::batch` + `add` | Change | Existing `Painter::extend` |
| ---: | ---: | ---: | ---: | ---: |
| 32 | 774.81 ns | 460.57 ns | **-40.6%** | 373.09 ns |
| 256 | 9.090 µs | 3.771 µs | **-58.5%** | 3.038 µs |
| 4096 | 97.440 µs | 59.600 µs | **-38.8%** | 50.955 µs |

The raw `Context::graphics_mut` / `PaintList::add` control measured 370.87 ns, 3.050 µs, and 48.445 µs respectively. `Painter::extend` remains the fastest safe API when callers only append shapes, while `Painter::batch` provides most of the lock-amortization benefit for callers that need per-shape indices, replacement, or mixed add/set operations. Retain.

## Experiment 4: membership-gated viewport-memory pruning — rejected

The candidate cached the exact `ViewportIdSet` in `Memory` and only retained per-viewport maps when membership changed. The snapshot was skipped during persistence and initialized empty so the first post-deserialization pass could not retain stale non-root state. The change also pruned `focus`, correcting an existing omission alongside `areas`, `interactions`, and `popups`; a focused test verified stable membership, shrink, expansion, and all four maps.

Measured against an immediately preceding Criterion baseline on CPUs 2-15, 100 samples per case:

| Workload | Unconditional pruning | Membership gate | Change |
| --- | ---: | ---: | ---: |
| Stable root viewport | 1.475 µs | 1.476 µs | +0.47% |
| Stable 32 viewports | 5.288 µs | 5.322 µs | -0.52% estimate, not significant (`p = 0.11`) |
| Membership change 32→16 | 11.991 µs | 51.993 µs | +186.9% |

Set equality replaced three sparse-map scans but did not measurably improve a complete stable pass. The membership-change regression includes dropping the stale `Focus` entries that upstream currently fails to prune, so it is partly the cost of corrected behavior rather than only the gate. Even so, the stable path does not justify another persistent membership snapshot. Revert the implementation and retain only these findings. The stale-focus cleanup should be evaluated separately as a correctness fix, not presented as an optimization.

## Experiment 5: conditional tessellation mesh reservation — accepted

For 32–4096 top-level rectangles sharing one positive clip rectangle and texture, the tessellator now processes the first shape normally and extrapolates its vertex/index counts to reserve the existing mesh's output buffers. The predictor performs no geometry work, rejects unsupported or heterogeneous input, and leaves all later shapes on the normal clip/texture/callback batching path. Reservation arithmetic is checked and fallible. A differential test verifies predictor rejection and exact mesh output against the unreserved path.

The first candidate used one unified iterator path and regressed the 256-item rejection control by 4.1%. Keeping the original loop intact when the predictor returns `None` removed that regression. The final fixture uses 8×8-point filled rectangles, which remain strictly above the tessellator's thin-rectangle line-conversion threshold. Final Criterion results on CPUs 2-15, 100 samples per case:

| Workload | No reservation | Conditional reservation | Change |
| --- | ---: | ---: | ---: |
| Homogeneous filled rectangles, 32 | 3.657 µs | 2.908 µs | **-18.84%** |
| Homogeneous filled rectangles, 256 | 25.482 µs | 22.057 µs | **-12.93%** |
| Homogeneous filled rectangles, 4096 | 396.74 µs | 352.87 µs | **-13.22%** |
| Heterogeneous rejection, 32 | 6.517 µs | 5.730 µs | **-10.68%** |
| Heterogeneous rejection, 256 | 45.149 µs | 45.734 µs | +1.01%, not significant (`p = 0.30`) |

The accepted path improves all targeted homogeneous sizes with no statistically measurable regression in the larger rejection-path control. Retain.

## Whole-demo validation

The uncapped native demo was measured after all experiments against upstream `34b39d564` with the same Immediate WGPU presentation, one-frame surface latency, continuous repainting, logging filter, release profile, and CPU affinity (CPUs 2-15). Four alternating 8–10 second runs were collected per binary; the first two one-second samples from every run and the first clock-ramp baseline run were excluded.

| Build | Mean FPS | Median FPS | Frame time from mean |
| --- | ---: | ---: | ---: |
| Upstream plus identical uncapped instrumentation | 3000.9 | 3004.5 | 0.333 ms |
| Optimization experiment branch | 3022.2 | 3040.6 | 0.331 ms |

The observed application-level change was **+0.71% FPS** (about **-0.002 ms/frame**), which is small enough to be visually imperceptible and within normal run-to-run variance for this harness. The result is consistent with the scope of the retained changes: the demo has no `Painter::batch` callers, the tessellation reservation only accepts an entirely homogeneous rectangle stream while normal demo frames contain mixed geometry, viewport gating was rejected, and pointer/one-atom savings are nanosecond-scale portions of the complete frame. These experiments demonstrate local opportunities, not a material whole-demo speedup.

## Whole-demo Painter batching adoption — rejected

A follow-up candidate used `Painter::batch` in the common non-selectable, text-only `AtomLayout` painting path, submitting the frame and all text atoms under one layer lookup and `Context` write lock. Selectable text, images, and nested layouts retained the original path. Atom snapshot tests and integration tests passed before measurement.

The no-batch release binary was preserved before rebuilding the candidate. Four order-balanced 8-second runs per binary used identical Immediate WGPU presentation, CPU affinity (CPUs 2-15), logging, and demo state; the first two one-second samples from each run were discarded.

| Atom painting | Mean FPS | Median FPS | Frame time from mean |
| --- | ---: | ---: | ---: |
| Individual `Painter` calls | 2910.0 | 2961.9 | 0.344 ms |
| `Painter::batch` | 2860.2 | 2855.1 | 0.350 ms |

The candidate changed mean FPS by **-1.71%** and was slower in both order panels, so it was reverted. This application path generally batches only a frame and one text shape; the predicate, branching, and broader code-path changes do not justify amortizing two submissions. The original 32–4096-shape microbenchmark remains valid for genuinely large indexed batches, but it should not be generalized to ordinary one-atom widgets.
