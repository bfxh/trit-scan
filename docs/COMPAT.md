# Compatibility and integration

## Engine dependency

The game engine depends on this repository; it does not vendor or copy it.

```toml
[dependencies]
trit-scan-core = { git = "https://github.com/bfxh/trit-scan", tag = "v0.1.0" }
```

For local development:

```toml
[dependencies]
trit-scan-core = { path = "../trit-scan/crates/trit-scan-core" }
```

The engine adapter maps:

| Engine concept | `trit-scan` |
|---|---|
| entity id | `Collider.entity` |
| collider shape | `Shape::{Sphere, Capsule, Obb, Aabb, Triangle}` |
| world transform | `Transform` |
| collision layer/mask | `layer` / `mask` |
| trigger flag | `is_trigger` |
| tick | `WorldSnapshot.tick` |
| motion history | `Trajectory` / `TrajectorySample` |

The adapter belongs in the engine repo. No engine type is imported by
`trit-scan`.

## BSHSQ

BSHSQ is the physics engine. `trit-scan` is an independent oracle:

- BSHSQ steps the world and produces colliders/trajectories;
- `trit-scan` checks the resulting snapshot;
- disagreement is a bug in one of them, never a silent pass.

Mapping notes:

- BSHSQ uses f32; convert to f64 at the adapter boundary.
- BSHSQ's contact tolerance (cross-platform ~1.2e-4) is not the scanner's
  epsilon; the scanner has its own `epsilon` (default 1e-4).
- BSHSQ's broadphase (`vxl-phys-broad`) is not reused; the scanner has its own
  BVH. Reusing it would couple the oracle to the thing it checks.

## `trit-gamescan`

Keep `trit-gamescan` for:

- structural rules (duplicate ids, dangling parents, cycles, non-finite
  transforms, zero scale, non-normalized quaternions, duplicate asset keys);
- chaos/recovery/replay phases.

Its `PenetrationOracle` can later call `trit-scan-core` for the penetration
rule. Until then:

- do not delete or move `trit-gamescan` code;
- do not make `trit-gamescan` depend on `trit-scan` in the same change that
  introduces `trit-scan` (keep the upgrade reversible);
- compare verdicts on the same snapshot before switching.

The migration is a **dependency swap**, not a code move:

```text
trit-gamescan::penetration::PenetrationOracle
        -> adapter -> trit-scan-core::scan
```

## Downstream agent

The agent contract is `trit-scan.agent/1` (see `AGENT-API.md`). It consumes:

- `ScanReport.verdict`;
- `findings` / `signals`;
- `stats`;
- `snapshot_hash`.

The agent must preserve `Unknown`; it must not treat an empty signal list as
proof of safety unless `verdict == Pass`.

## Schema versioning

- `schemas/world.schema.json`, `report.schema.json`, `signal.schema.json`,
  `trajectory.schema.json` describe the JSON shapes.
- Additive fields are allowed.
- Removing/renaming fields or changing verdict semantics requires a new
  protocol/version.
- `snapshot_hash` is the regression anchor; store it with every report.

## Unsafe / platform

- Core is `#![forbid(unsafe_code)]`; FFI is the only crate with `unsafe`.
- C ABI catches panics and returns JSON errors.
- No `wgpu`, no engine, no MCP in core.
- Windows/macOS/Linux are the target CI platforms; WASM is not a v0.1 target.

## What would break compatibility

- changing `Verdict` semantics (`Unknown` -> `Pass`);
- changing normal convention (A -> B) or depth sign;
- changing signal `kind` strings;
- changing `snapshot_hash` canonicalization;
- removing the C ABI symbols;
- changing JSON-RPC protocol string without a new version.
