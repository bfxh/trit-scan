# trit-scan design

> Status: v0.1 design + working core. This document separates **implemented**,
> **planned**, and **out of scope**. Claims without a test or benchmark are not
> performance claims.

---

## 0. One sentence

`trit-scan` is a **standalone, deterministic, three-valued clipping oracle** for
game worlds: it finds penetration and tunneling fast enough to run beside a
simulation, and it explains the result with findings, signals, and trajectories
that an agent can consume.

It is **not** a physics solver, renderer, engine, or MCP server.

---

## 1. Why a new repository

### 1.1 The existing scanner

`trit-gamescan` Phase 0 is a correctness oracle:

- O(n²) pair loop over all prepared colliders;
- f64 sphere / capsule / box only;
- discrete overlap only, no swept CCD;
- no mesh / visual bounds;
- no trajectory / signal stream;
- `Ternary` verdict with `Unknown` for unsupported cases.

It is useful for structural scanning and chaos/recovery, but it cannot answer
"did this projectile pass through a wall between tick 80 and tick 81?" and it
cannot scale to thousands of colliders at 60 Hz.

### 1.2 The upgrade

`trit-scan` keeps the semantics that matter (`Pass / Fail / Unknown`) and
rebuilds the detection layer:

| Layer | v0.1 |
|---|---|
| Broadphase | BVH, sorted candidate pairs |
| Narrowphase | sphere / capsule / OBB / AABB / sphere-triangle |
| CCD | swept sphere/capsule vs AABB/OBB |
| Trajectory | ring buffer, interpolation, swept AABB, velocity |
| Signals | contact / tunnel / unknown / stats |
| Agent | JSON-RPC over stdio |
| Formal core | Lean 4 theorems + CI |

### 1.3 Why not put it in the game repo

The scanner is a dependency, not a subsystem:

- it has no engine types, no renderer, no `wgpu`, no MCP;
- it can be tested in isolation with synthetic snapshots;
- the engine adapter is a thin mapping layer in the engine repo;
- other consumers (BSHSQ, tools, agents) can use it without pulling the engine.

This is the same separation as `trit-core` vs `trit-fml`: semantics in a small
crate, engine coupling in an adapter.

---

## 2. Goals / non-goals

### 2.1 Goals

1. **Fast enough for a game loop**: BVH broadphase, no O(n²) pair loop.
2. **No tunneling**: swept queries along trajectories, not just endpoint overlap.
3. **Honest**: unsupported geometry returns `Unknown`; no silent `Pass`.
4. **Explainable**: every failure has a contact, normal, points, depth, TOI,
   and a stable signal.
5. **Agent-ready**: stable JSON-RPC contract; `Unknown` preserved.
6. **Formally checked core**: Lean theorems for the invariants that are
   mathematical, not implementation-specific.
7. **Standalone**: no engine / renderer / GPU / MCP dependency in core.

### 2.2 Non-goals (v0.1)

- general rigid-body dynamics / contact resolution;
- mesh-mesh, mesh-capsule, general convex GJK/EPA;
- GPU broadphase;
- incremental BVH refit;
- visual-bounds / splat-field penetration;
- network protocol / MCP server;
- engine adapters.

These are explicit future milestones, not hidden gaps.

---

## 3. Architecture

```text
                 ┌─────────────────────────────┐
                 │ WorldSnapshot                │
                 │ colliders + transforms       │
                 │ trajectories                 │
                 └──────────────┬──────────────┘
                                │ resolve
                 ┌──────────────▼──────────────┐
                 │ BVH broadphase               │
                 │ candidate pairs (i<j)        │
                 └──────────────┬──────────────┘
                                │
        ┌───────────────────────┼───────────────────────┐
        │                       │                       │
┌───────▼────────┐   ┌──────────▼──────────┐   ┌────────▼─────────┐
│ narrowphase     │   │ swept CCD           │   │ trajectory        │
│ sphere/capsule  │   │ sphere/capsule      │   │ interpolation     │
│ OBB/AABB/tri    │   │ vs AABB/OBB         │   │ swept AABB        │
└───────┬────────┘   └──────────┬──────────┘   └────────┬─────────┘
        │                       │                       │
        └───────────────────────┼───────────────────────┘
                                │
                 ┌──────────────▼──────────────┐
                 │ Verdict + Findings + Signals│
                 └──────────────┬──────────────┘
                                │
        ┌───────────────────────┼───────────────────────┐
        │                       │                       │
   CLI (JSON)              C ABI (JSON)           Agent (JSON-RPC)
```

The scanner is stateless per call. `WorldSnapshot` is the only input; the
report is the only output. This makes it replayable, testable, and safe to run
in parallel across worlds.

---

## 4. Data model

### 4.1 Collider

```rust
pub struct Collider {
    pub entity: u64,
    pub shape: Shape,          // local or world
    pub transform: Transform,  // local -> world
    pub local_offset: Vec3,
    pub layer: u32,
    pub mask: u32,
    pub is_trigger: bool,
    pub enabled: bool,
}
```

- `Shape` is local by default; `world_shape()` applies `transform` and
  `local_offset`.
- Sphere/capsule require uniform scale; non-uniform returns `Unknown`
  (`ShapeError::NonUniformScale`), never a fake pass.
- Layer/mask are bidirectional: both `a.mask & (1 << b.layer)` and
  `b.mask & (1 << a.layer)` must be set.
- Triggers are skipped by default; `include_triggers` opts in.
- Disabled colliders are skipped.

### 4.2 WorldSnapshot

```rust
pub struct WorldSnapshot {
    pub adapter: String,
    pub tick: u64,
    pub colliders: Vec<Collider>,
    pub trajectories: Vec<Trajectory>,
}
```

- `canonicalize()` sorts colliders by `(entity, layer, mask, shape kind)` and
  trajectory samples by tick.
- `stable_hash()` is BLAKE3 over canonical JSON. Hash changes when geometry
  changes; it is the recovery/regression anchor.
- The adapter string is not interpreted by core; it is for diagnostics.

### 4.3 Verdict

```rust
pub enum Verdict { Pass, Fail, Unknown }
```

Kleene conjunction:

| a | b | a & b |
|---|---|---|
| Fail | any | Fail |
| Unknown | Pass | Unknown |
| Unknown | Unknown | Unknown |
| Pass | Pass | Pass |

`Unknown` is not `false`; it means "not checked / unsupported / budget exceeded".
An agent must not turn it into a pass.

---

## 5. Broadphase

### 5.1 BVH

- Top-down build.
- Leaf size 4.
- Split axis = longest centroid extent.
- Split at median; tie-break by original index.
- Node AABB = union of child AABBs.
- Query is iterative with an explicit stack (no recursion on the hot path).
- Pairs are `(i, j)` with `i < j`, sorted and deduped for determinism.

### 5.2 Why BVH first

- Works for static and dynamic scenes.
- Handles non-uniform object sizes better than a fixed grid.
- Build is O(n log n); pair query is output-sensitive.
- Incremental refit is a later optimization; v0.1 rebuilds per scan.

### 5.3 Determinism

- Sorting uses `total_cmp` and index tie-break.
- Pair order is canonical.
- `HashMap` iteration order is never used.
- Parallelism (future) must merge pairs by index order, not completion order.

### 5.4 Future

- incremental BVH refit for moving colliders;
- spatial hash comparison for uniform-size scenes;
- SIMD AABB tests;
- optional GPU broadphase behind a feature, with CPU verification of the
  candidate set (GPU order must not change the report).

---

## 6. Narrowphase

### 6.1 Implemented pairs

| A | B | Method |
|---|---|---|
| sphere | sphere | distance vs radius sum |
| sphere | capsule | closest point on segment |
| capsule | capsule | segment-segment closest points |
| sphere | OBB | local clamp + face fallback |
| capsule | OBB | segment-AABB interval + ternary search |
| OBB | OBB | 15-axis SAT |
| AABB | any | convert to OBB |
| sphere | triangle | closest point on triangle |

### 6.2 Contact

```rust
pub struct Contact {
    pub depth: f64,
    pub normal: Vec3,   // from A to B
    pub point_a: Vec3,
    pub point_b: Vec3,
    pub toi: Option<f64>,
}
```

- Normal convention is **A -> B** for every pair.
- `flip()` swaps points and negates normal when the pair is reversed.
- Depth is positive for overlap; zero/negative is separated.
- `toi` is `None` for discrete contacts, `Some(t)` for swept contacts.

### 6.3 Unsupported

`NarrowResult::Unsupported(reason)` is converted to a `Finding` with
`Verdict::Unknown` and a `SignalKind::Unknown`. Unsupported pairs are not
skipped silently.

v0.1 unsupported:

- triangle vs capsule/OBB/triangle;
- mesh-mesh;
- general convex GJK/EPA;
- non-uniform scaled sphere/capsule.

### 6.4 Why f64

- The scanner is an oracle; robustness beats raw throughput in v0.1.
- f32/SIMD fast path + f64 fallback is a planned optimization; the public
  contract stays the same.
- A fast path must never change `Unknown` into `Pass`; near-threshold cases
  fall back to f64 or `Unknown`.

---

## 7. Swept CCD

### 7.1 Swept sphere vs AABB

Analytic ray vs expanded AABB (Minkowski sum):

1. expand AABB by sphere radius;
2. slab test with `origin = sphere.center`, `dir = velocity * dt`;
3. first `t` in `[0, 1]` is the TOI;
4. entry axis/sign gives the contact normal.

### 7.2 Swept sphere vs OBB

Transform the ray into OBB local space; expand half extents by radius; slab
test; transform the normal back.

### 7.3 Capsule vs AABB/OBB

Conservative advancement:

1. compute closest segment-AABB distance at current `t`;
2. if `distance - radius <= EPS`, hit;
3. otherwise advance normalized `t` by `(distance - radius) / |velocity * dt|`;
4. stop after `max_iterations` or when `t > 1`.

The denominator is the travel distance over the query, not speed per second.
The default has no minimum step. A positive `min_advance` can overshoot;
finite iteration limits and floating-point distance estimates can miss hits.

### 7.4 AABB-level false positives

`SweepHit` against a target AABB is conservative. The scanner re-runs
narrowphase at `TOI + 1e-6`; if the narrowphase says separated, the hit is
discarded. This rejects AABB-level false positives without losing real hits.

### 7.5 Tunneling definition

Given a moving entity with samples at tick `t0` and `t1`:

- if either endpoint already overlaps, the discrete scan owns it;
- otherwise, if a swept query finds a contact at some `TOI`, and narrowphase
  at that TOI confirms contact, emit `SignalKind::Tunnel`;
- severity is at least `High`; `toi` is attached to the contact.

---

## 8. Trajectories

### 8.1 Sample model

```rust
pub struct TrajectorySample {
    pub tick: u64,
    pub transform: Transform,
}

pub struct Trajectory {
    pub entity: u64,
    pub samples: Vec<TrajectorySample>,
}
```

- Samples are strictly increasing by tick; `push` replaces the same tick.
- `sample_at(tick)` linearly interpolates translation/scale and lerps the
  quaternion (shortest arc, normalized).
- `velocity(t0, t1, tick_hz)` is `(end.translation - start.translation) / dt`.
- `swept_aabb(shape)` unions the world AABB at every sample.

### 8.2 Bounded buffer

```rust
pub struct TrajectoryBuffer {
    pub capacity_per_entity: usize,
    pub trajectories: BTreeMap<u64, VecDeque<TrajectorySample>>,
}
```

- Fixed capacity per entity; oldest samples drop.
- `snapshot()` exports a plain `Vec<Trajectory>` for the scanner.
- Memory is bounded by entities × capacity × sample size.

### 8.3 Export

The same `Trajectory` structure is serialized in reports and can be written as
`.trj.json` (see `schemas/trajectory.schema.json`). Binary/columnar export is a
later optimization; JSON is the stable v0.1 contract.

---

## 9. Signals

### 9.1 Kinds

| Kind | Meaning |
|---|---|
| `ContactBegin` | a discrete penetration was found at this tick |
| `ContactPersist` | same pair still overlapping (future pair cache) |
| `ContactEnd` | pair separated (future pair cache) |
| `Tunnel` | swept contact between ticks, endpoints separated |
| `Unknown` | unsupported / invalid / budget |
| `BroadphaseStats` | candidate/node counts |
| `ScanFinding` | aggregate finding |
| `TrajectorySample` | optional sample export |

### 9.2 Ordering

Signals are ordered by:

```text
(tick, kind_rank, entity_a, entity_b, id)
```

`Unknown` ranks before `Tunnel`, before findings, before contacts, before
stats. The order is deterministic across runs.

### 9.3 Drop policy

The bus is bounded. When full:

1. drop the oldest `ContactPersist` / `ContactEnd` / `TrajectorySample` /
   `BroadphaseStats`;
2. otherwise drop the oldest signal.

Never silently drop a **new** `Unknown` or `Tunnel` if a lower-value signal can
be dropped instead.

### 9.4 Agent contract

Signals are JSON objects with stable field names. An agent should:

- treat `Unknown` as "needs more evidence", not "safe";
- use `entities`, `depth`, `normal`, `toi` for localization;
- correlate `Tunnel` with the trajectory samples around the tick;
- never infer a pass from an empty signal list unless the report verdict is
  `Pass`.

---

## 10. Lean core

See [`LEAN.md`](LEAN.md). Summary:

- `Verdict.and` K3 laws (Unknown & Pass ≠ Pass).
- Interval disjointness -> no common integer point.
- 3D box disjointness -> no common point.
- SAT separating axis -> no overlap on that axis.
- A distance step in `[0, gap]` leaves a remaining distance in `[0, gap]`.
- Accepted integer tick updates preserve the TOI bounds.

These are **model-level** theorems. They do not prove the Rust implementation
is a refinement of the model; that is the role of conformance tests and future
refinement work. Do not overclaim.

---

## 11. Performance plan

### 11.1 What is fast now

- BVH broadphase removes the O(n²) pair loop.
- Candidate pairs are sorted once; narrowphase runs only on overlaps.
- Sweep runs only for entities with trajectories and interacting targets.
- No allocations in the narrowphase hot path (except small `Vec`s for OBB axes;
  future reuse).

### 11.2 Targets (to be measured, not claimed)

| Scene | Target |
|---|---|
| 10k colliders, sphere/capsule/box, one tick | < 1 ms on 8-core desktop |
| 100k static AABBs, BVH build | < 20 ms |
| 1k moving colliders, BVH query | < 1 ms |
| 1k fast projectiles, CCD | < 0.5 ms |
| 1M triangle mesh BVH build | < 1 s |
| 1k sphere-vs-mesh queries | < 2 ms |

Every number in `PERFORMANCE.md` must include CPU model, compiler, build flags,
scene, and a same-machine baseline. No cross-machine apples-to-oranges.

### 11.3 Future fast paths

- f32 SIMD narrowphase + f64 fallback;
- incremental BVH refit;
- pair cache (persist/end signals);
- parallel narrowphase with deterministic merge;
- optional GPU broadphase with CPU verification;
- mesh BVH and sphere/capsule-vs-mesh.

---

## 12. Agent compatibility

The agent contract is **JSON-RPC 2.0 over stdio**, one JSON object per line.
It is intentionally not MCP-specific; an MCP server can wrap it later.

Methods:

- `hello` -> protocol/version/features/verdicts;
- `scan` -> full `ScanReport`;
- `sweep` -> scan with `enable_sweep = true`;
- `trajectory.query` -> sample/velocity at a tick.

See [`AGENT-API.md`](AGENT-API.md).

The contract is versioned (`trit-scan.agent/1`). Breaking changes require a new
protocol string. `Unknown` is preserved end-to-end.

---

## 13. Integration

### 13.1 Game engine

The engine's deterministic backend builds a `WorldSnapshot` each tick:

```text
engine colliders -> Collider { entity, shape, transform, layer, mask }
engine tick      -> WorldSnapshot.tick
engine motion    -> TrajectorySample { tick, transform }
```

It calls `scan()` and consumes:

- `report.verdict` for the gate;
- `report.findings` for human/agent messages;
- `report.signals` for the event stream;
- `report.stats` for budget/perf telemetry.

The adapter lives in the engine repo. No engine types leak into `trit-scan`.

### 13.2 BSHSQ

BSHSQ is the physics engine. `trit-scan` is an independent oracle:

- BSHSQ produces world colliders and trajectories;
- `trit-scan` checks them;
- a disagreement is a bug in one of them, not a silent pass.

The adapter can map BSHSQ `Shape`/`Transform` to `trit-scan` types. The scanner
does not depend on BSHSQ.

### 13.3 `trit-gamescan`

Keep `trit-gamescan` for structural rules, chaos, and recovery. Its
`PenetrationOracle` can later call `trit-scan-core`; until then, the two
scanners coexist. No code is moved or deleted by this repo.

### 13.4 Rendering / GPU

The scanner is CPU-only in v0.1. GPU broadphase is a future feature. It must
not change the report; GPU candidate order is verified/normalized on CPU.

---

## 14. Milestones

| Milestone | Deliverable | Acceptance |
|---|---|---|
| **M0 (done)** | core + CLI + FFI + agent + Lean | `cargo test --workspace`; `lake build`; examples |
| **M1** | pair cache + contact persist/end | same pair state across ticks; no duplicate signals |
| **M2** | mesh BVH + sphere/capsule-vs-mesh | 1M tri build <1s; 1k queries <2ms; `Unknown` for unsupported |
| **M3** | SIMD/f32 fast path + f64 fallback | same verdicts on golden set; measured speedup |
| **M4** | incremental BVH + parallel narrowphase | thread count does not change report; 10k @ <1ms |
| **M5** | optional GPU broadphase | GPU/CPU candidate parity; no report drift |

---

## 15. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| f64 slower than expected | misses game-loop budget | f32 fast path + f64 fallback; benchmark first |
| BVH rebuild cost | dynamic scenes slow | incremental refit in M4 |
| AABB-level sweep false positives | extra narrowphase | TOI re-check; already implemented |
| capsule conservative advancement slow | projectile cost | analytic capsule sweep later |
| Lean model ≠ Rust | overclaim | conformance tests; call it model-level |
| mesh narrowphase scope creep | delays core | explicit M2, not v0.1 |
| agent contract drift | dependent agent breaks | versioned protocol + schema hash |
| GPU nondeterminism | report drift | CPU verification; feature-gated |

---

## 16. Design decisions

| Decision | Choice | Rejected | Why |
|---|---|---|---|
| Repo boundary | standalone library | code inside game repo | dependency, isolation, reuse |
| Broadphase | BVH | O(n²), fixed grid | non-uniform sizes, output-sensitive |
| Precision | f64 oracle first | f32-only | robustness; fast path later |
| CCD | swept + TOI | endpoint-only | tunneling is the actual bug |
| Unsupported | `Unknown` | skip / pass | honesty |
| Signals | structured stream | log strings | agent/tool consumption |
| Trajectory | bounded ring | unbounded history | memory safety |
| Formal | Lean model + CI | prose only | machine-checkable invariants |
| Agent | JSON-RPC stdio | engine-specific RPC | portability |
| GPU | future, feature-gated | GPU-first | determinism, scope |
