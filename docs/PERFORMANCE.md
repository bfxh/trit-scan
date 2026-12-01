# Performance

## Rule zero

No performance claim without:

- CPU model, core count, RAM;
- OS and compiler version;
- build profile and flags;
- scene description and entity count;
- same-machine baseline for any "faster than X" claim.

The tables below are **targets**, not measurements. They are deliberately
modest until CI has a benchmark runner.

## Targets

| Scene | Target (8-core desktop) |
|---|---|
| 10k colliders, sphere/capsule/OBB, one tick | < 1 ms |
| 100k static AABBs, BVH build | < 20 ms |
| 1k moving colliders, BVH query | < 1 ms |
| 1k fast projectiles, CCD | < 0.5 ms |
| 1M triangle mesh BVH build (M2) | < 1 s |
| 1k sphere-vs-mesh queries (M2) | < 2 ms |

These targets are aggressive for f64 + OBB SAT. They are the reason for the
planned f32/SIMD fast path and incremental BVH. If a target is not met, the
honest response is to lower it or optimize, not to relabel a slower number.

## Current v0.1 behavior

- BVH rebuilds each scan; no refit.
- Narrowphase is scalar f64.
- OBB-OBB is 15-axis SAT; capsule-OBB uses a ternary search.
- Sweep runs only for entities with trajectories and interacting targets.
- No pair cache, so every discrete overlap emits `ContactBegin`.

This is enough to remove O(n²) pair testing and to detect tunneling, but it is
not yet a 10k-game-loop scanner.

### Local baseline (not a target)

Measured 2026-12-01 on:

- Intel Core Ultra 7 270K Plus, 24 cores / 24 threads;
- rustc 1.99.0, `--release` (`lto=thin`, `codegen-units=1`);
- 10,000 non-overlapping spheres, radius 0.001, spacing 0.01, no pairs;
- `trit-scan bench --colliders 10000 --radius 0.001`.

Result: **11.8828 ms** total scan (includes canonical hash + BVH build + query;
0 candidate pairs, 7,711 BVH nodes). Debug build was ~116 ms; do not compare
debug numbers. Removing a duplicate canonical clone moved this from 13.30 ms
to 11.88 ms; the remaining gap is BVH build/query + JSON hash.

This is **above** the 1 ms target. It is recorded as a baseline, not a
performance claim. The gap is exactly why M1 (incremental BVH) and M3
(f32/SIMD/hash fast path) exist. If the target is not reachable, lower it or
optimize — do not relabel the number.

## Benchmark protocol

When a benchmark is added:

1. Fixed seed and fixed scene generator.
2. Warm up once; measure N repetitions; report median and p95.
3. Compare against a named baseline on the same machine.
4. Store raw JSON results in `bench/results/` with the date, CPU, compiler,
   and commit.
5. Never compare across machines or compiler flags without saying so.
6. Track both `scan` and `build_bvh` separately; a fast query with a slow build
   is not a fast scanner.

## Optimization order

1. Avoid repeated world-shape resolution and AABB recomputation.
2. Reuse OBB axis vectors; avoid allocations in `obb_obb`.
3. f32 fast path for sphere/capsule/AABB; f64 fallback near thresholds.
4. SIMD AABB tests and sphere distances.
5. Incremental BVH refit for moving colliders.
6. Pair cache for persist/end signals.
7. Parallel narrowphase with deterministic merge.
8. GPU broadphase (optional, feature-gated, CPU verified).

## Why no GPU in v0.1

- The correctness contract and Lean model are CPU-first.
- GPU broadphase can change candidate order; the report must not change.
- A GPU path without CPU verification would make `Unknown`/`Pass` semantics
  harder to defend.
- The engine's GPU renderer is a separate concern; the scanner is an oracle.

GPU is a milestone, not a substitute for the CPU core.
