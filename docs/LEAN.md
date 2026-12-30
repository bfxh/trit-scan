# Lean verification

## What this is

The `lean/` directory contains a small Lean 4 library, `TritScan`, that states
and proves the **mathematical invariants** the scanner relies on. It is checked
in CI with `lake build`.

This is a **model-level** proof. It does not prove that the Rust implementation
is a refinement of the Lean model. That is intentional: refinement proofs over
f64 geometry are a much larger project. The Lean core gives us:

- a precise statement of the K3 verdict algebra;
- the disjointness facts the broadphase depends on;
- the SAT separating-axis fact;
- a nonnegative distance step bounded by the gap leaves a gap in `[0, gap]`;
- an accepted integer tick update from an in-range time stays in range and
  never moves backwards. This does not establish the Rust TOI formula.

Conformance tests (Rust) and future refinement work close the gap between model
and implementation.

## Toolchain

Use the version pinned in [`lean-toolchain`](../lean/lean-toolchain). No mathlib is required; the library imports
only `Init` and uses `omega` for integer arithmetic.

Local build:

```bash
cd lean
lake build
```

CI uses the same command. `lean`/`lake` must be on `PATH`; on the author's
machine they live under `~/.elan/bin`.

## Modules

| Module | Content |
|---|---|
| `TritScan/Basic.lean` | `Verdict`, K3 `and`, Unknown-not-Pass lemmas |
| `TritScan/Interval.lean` | integer intervals, disjointness, no common point |
| `TritScan/Box.lean` | 3D boxes, axis-wise disjointness, no common point |
| `TritScan/Sat.lean` | axis projection, separating axis soundness |
| `TritScan/Sweep.lean` | conservative step safety, TOI range |
| `TritScan/Soundness.lean` | summary theorem bundling the above |
| `TritScan.lean` | library root |

## Theorems

- `Verdict.fail_and`, `Verdict.and_fail`, `Verdict.unknown_and_pass`,
  `Verdict.pass_and_unknown`
- `Verdict.unknown_and_pass_not_pass` (`decide`)
- `Interval.disjoint_no_common`
- `Interval.disjoint_no_common'` (contains form)
- `Box3.disjoint_no_common`
- `AxisProjection.separated_not_overlap`
- `sat_separating_axis_sound`
- `SweepStep.safe_step_does_not_cross`, `SweepStep.remaining_bounds`
- `Toi.in_range_nonneg`, `Toi.in_range_le_dt` (projections of the precondition)
- `Toi.advance_in_range` (preservation for an accepted tick update)
- `soundness_summary` (bundles the four core facts)

The summary theorem is the CI gate: if any core fact regresses, `lake build`
fails.

## What is not proven

- f64 arithmetic behavior (rounding, NaN, infinities);
- the Rust BVH build/query is a refinement of the box model;
- sphere/capsule/OBB Euclidean geometry (no mathlib Euclidean space);
- sweep TOI formulas;
- signal bus drop policy;
- serialization / schema compatibility;
- engine adapter correctness.

These are covered by Rust unit tests, golden JSON, and future work. Do not
describe the Lean core as "the scanner is verified"; describe it as "the
scanner's core invariants are machine-checked".

## Adding a theorem

1. State the invariant in a module with the smallest possible imports.
2. Prefer `Int`/`Nat` and `omega` over mathlib for the core.
3. Add it to `Soundness.lean` if it is a top-level guarantee.
4. Add a Rust test that exercises the corresponding code path.
5. Run `lake build` and `cargo test --workspace`.

## CI

`.github/workflows/ci.yml` runs:

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd lean && lake build
```

If Lean setup is unavailable on a runner, the Lean job is separate and
blocking; do not merge with a red Lean job.
