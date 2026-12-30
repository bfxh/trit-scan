# trit-scan · Collision diagnostics for Rust games

**Did a fast object pass through a wall between two frames?** Give `trit-scan` the collision shapes and their positions over time. It reports overlaps, possible tunneling and cases where the data is insufficient. You can run it on a saved scene without starting a renderer.

[Run the examples](#quick-start) · [Read a verdict](#three-valued-contract) · [Track motion](docs/TRAJECTORIES.md) · [Check the proof scope](docs/LEAN.md)

[![A sphere reaches the near face of the wall at 45% of its path](docs/media/sweep-preview.gif)](docs/media/sweep.mp4)

[Still frame at first contact](docs/media/sweep.png)

[Watch the 10-second illustration](docs/media/sweep.mp4) · [Inspect the sample trajectory](examples/world-tunnel.json)

## Two frames can miss a collision

A ball starts on one side of a wall and ends on the other. Neither snapshot overlaps the wall. A **static check** only sees those endpoints. A **sweep** checks the path between them and estimates the first hit as a fraction of the interval: in this example the sphere moves from `z = −2` to `+2`. Its radius is `0.1`, so it first touches the wall at `z = −0.2` (sphere center). That is `1.8 / 4 = 0.45` of the path, not 0.45 seconds. The animation illustrates linear motion between the samples; it is not a recording of the solver.

Use `examples/world-static-overlap.json` for a contact at one instant and `examples/world-tunnel.json` for motion between samples. Both are intentional failure cases: the CLI should exit with code `1`. An `Unknown` verdict means the scanner could not decide. Do not count it as a pass.

The Rust library is independent of the game engine and renderer. The CLI reads snapshots; the JSON-RPC adapter lets other tools request scans.

## Why

The existing `trit-gamescan` penetration oracle is Phase 0: O(n²) pair testing, f64 sphere/capsule/box, no broadphase, no CCD/swept queries, no mesh-level checks, no trajectory, no signal stream. That is fine as a correctness oracle, but it is not fast enough to sit in a game loop and it cannot explain *how* a fast object passed through a wall.

`trit-scan` is the upgrade path:

| Problem | `trit-scan` |
|---|---|
| O(n²) pair testing | BVH broadphase, sorted candidate pairs |
| Discrete-only detection | swept sphere/capsule vs AABB/OBB, TOI |
| "It overlapped at tick N" | trajectory + `Tunnel` signal between ticks |
| Unsupported shapes silently pass | `Unknown`, never `Pass` |
| Binary pass/fail | K3 verdict + findings + signals |
| No machine-checkable core | Lean 4 theorems for broadphase/SAT/verdict/sweep invariants |
| No agent contract | line-delimited JSON-RPC, stable schema, `Unknown` preserved |

---

## Status (v0.1)

Implemented:

- `WorldSnapshot` with canonical hash, colliders, transforms, trajectories.
- `Bvh` broadphase (top-down median split, leaf size 4).
- Narrowphase: sphere-sphere, sphere-capsule, capsule-capsule, sphere-OBB, capsule-OBB, OBB-OBB, AABB wrappers, sphere-triangle.
- Swept CCD: analytic sphere-vs-AABB/OBB, conservative advancement capsule-vs-AABB/OBB.
- Trajectory ring buffer, interpolation, swept AABB, velocity.
- Structured signals: `ContactBegin`, `ContactPersist`, `ContactEnd`, `Tunnel`, `Unknown`, `BroadphaseStats`, `ScanFinding`, `TrajectorySample`.
- CLI (`trit-scan scan`), C ABI (`trit_scan_run`), JSON-RPC agent (`trit-scan-agent`).
- Lean 4 core: `Verdict`, interval/box disjointness, SAT axis soundness, bounded distance steps and integer TOI updates (not the floating-point solver).
- Tests: Rust unit, golden and FFI integration; Lean build; CLI examples.

Explicitly not in v0.1:

- mesh-mesh / mesh-capsule narrowphase;
- general convex GJK/EPA;
- GPU broadphase;
- incremental BVH refit;
- SIMD fast path;
- full engine adapter.

Those are milestones, not silent claims.

---

## Quick start

```bash
cargo test --workspace

# static overlap -> Fail, exit 1
cargo run -p trit-scan-cli -- scan \
  --input examples/world-static-overlap.json \
  --config examples/config.json

# fast sphere through a thin wall -> Tunnel, exit 1
cargo run -p trit-scan-cli -- scan \
  --input examples/world-tunnel.json \
  --config examples/config.json

# local baseline: 10k non-overlapping spheres
cargo run --release -p trit-scan-cli -- bench --colliders 10000
```

Lean:

```bash
cd lean
lake build
```

Agent:

```bash
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"hello"}' \
  | cargo run -q -p trit-scan-agent
```

C ABI:

```c
const char* report = trit_scan_run(world_json, config_json);
/* ... use report ... */
trit_scan_free_string(report);
```

---

## Architecture

```text
WorldSnapshot (colliders + transforms + trajectories)
        │
        ├─ resolve local shapes -> world shapes
        ├─ BVH broadphase -> candidate pairs
        ├─ narrowphase -> Contact / Separated / Unsupported
        ├─ swept trajectories -> TOI / Tunnel
        └─ Verdict + Findings + Signals
                │
        CLI / C ABI / JSON-RPC agent
```

The scanner is an **oracle**, not a physics solver. It answers:

- Is there a penetration at this tick?
- Which entities, how deep, along which normal?
- Did a fast object pass through a thin wall between ticks A and B?
- What evidence supports the verdict, and what is still `Unknown`?

---

## Three-valued contract

- `Pass` = checked and no violation.
- `Fail` = checked and violation found.
- `Unknown` = unsupported geometry, invalid data, budget exceeded, or insufficient evidence.

`Unknown` is **never** coerced to `Pass`. An agent must preserve this distinction in its own planning and reporting.

---

## Relationship to the game engine

The engine's backend calls `trit-scan` on a snapshot each tick (or on a trajectory window). The engine does **not** copy this code into its repository; it depends on this repo:

```toml
[dependencies]
trit-scan-core = { git = "https://github.com/bfxh/trit-scan", tag = "v0.1.0" }
```

The engine adapter is a thin layer that maps engine colliders to `Collider`/`Shape` and engine ticks to `TrajectorySample`. It belongs in the engine repo, not here.

`trit-gamescan` remains the structural/chaos/recovery scanner. Its penetration rule can later delegate to `trit-scan-core`; this repo does not move or delete that code.

---

## Docs

- [`docs/DESIGN.md`](docs/DESIGN.md) — full design, data model, algorithms, milestones.
- [`docs/LEAN.md`](docs/LEAN.md) — what is formally checked, and what is not.
- [`docs/SIGNALS.md`](docs/SIGNALS.md) — signal schema and ordering.
- [`docs/TRAJECTORIES.md`](docs/TRAJECTORIES.md) — runtime trajectory format and tunnel semantics.
- [`docs/AGENT-API.md`](docs/AGENT-API.md) — stable JSON-RPC contract.
- [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md) — targets and benchmark protocol.
- [`docs/COMPAT.md`](docs/COMPAT.md) — engine / BSHSQ / `trit-gamescan` integration.

---

## License

MIT OR Apache-2.0.
