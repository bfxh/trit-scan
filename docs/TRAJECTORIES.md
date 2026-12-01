# Trajectories

A trajectory is the runtime motion history of an entity. It is the input that
turns "overlap at tick N" into "passed through a wall between tick N and N+1".

## Format

```json
{
  "entity": 1,
  "samples": [
    {
      "tick": 0,
      "transform": {
        "translation": { "x": 0.0, "y": 0.0, "z": -2.0 },
        "rotation": [0.0, 0.0, 0.0, 1.0],
        "scale": { "x": 1.0, "y": 1.0, "z": 1.0 }
      }
    },
    {
      "tick": 1,
      "transform": {
        "translation": { "x": 0.0, "y": 0.0, "z": 2.0 },
        "rotation": [0.0, 0.0, 0.0, 1.0],
        "scale": { "x": 1.0, "y": 1.0, "z": 1.0 }
      }
    }
  ]
}
```

- `samples` must be strictly increasing by `tick`.
- `push` with an existing tick replaces the old sample.
- Empty trajectories are allowed but produce no sweep results.

## Interpolation

`sample_at(tick)`:

- clamps to the first/last sample;
- finds the bracketing pair;
- lerps translation and scale;
- slerps rotation along the shortest arc, normalized;
- returns `None` only for an empty trajectory.

`velocity(t0, t1, tick_hz)`:

```text
(end.translation - start.translation) / ((t1 - t0) / tick_hz)
```

This is a constant-velocity approximation over the interval. It is enough for
tunneling detection; it is not a motion model.

## Swept AABB

`swept_aabb(shape)` unions the world AABB at every sample. This is the
broadphase bound for a moving entity. It is conservative: a curved path between
samples may leave the union, but the union contains all sampled positions. For
high-curvature motion, add more samples or use the swept primitive itself.

## Tunnel semantics

For a moving entity and a target:

1. If either endpoint overlaps the target, the discrete scan owns the failure.
2. Otherwise, build the moving shape at `t0`, compute velocity to `t1`, and
   run a swept query against the target's AABB.
3. If a `SweepHit` is found, re-run narrowphase at `TOI + 1e-6`:
   - `Contact` -> emit `Tunnel` (severity >= High, `toi` set);
   - `Separated` -> discard (AABB-level false positive);
   - `Unsupported` -> emit `Unknown`.
4. If no hit, no tunnel signal.

The `1e-6` nudge exists because analytic TOI lands exactly at depth 0, which
narrowphase correctly reports as separated. The nudge moves just inside the
surface; the resulting depth is tiny (order 1e-6) but the contact is real.

## Buffer

`TrajectoryBuffer`:

```rust
pub struct TrajectoryBuffer {
    pub capacity_per_entity: usize,
    pub trajectories: BTreeMap<u64, VecDeque<TrajectorySample>>,
}
```

- Fixed capacity per entity; oldest samples drop.
- `snapshot()` returns plain `Vec<Trajectory>` for serialization/scan.
- Memory bound: `entities * capacity * sizeof(sample)`.
- This is a recording buffer, not a replay log. For replay, persist samples in
  the engine's command log.

## Why bounded

Unbounded history grows with play time and eventually OOMs. A bounded ring is
enough for CCD, recent-signal explanation, and agent queries. If a consumer
needs full history, it should store it outside the scanner.

## Export

JSON is the stable v0.1 export. A future `.trj` binary format may use
columnar/quantized transforms; it must round-trip to the same JSON values or
declare lossy quantization. No binary format is promised in v0.1.

## Agent queries

`trajectory.query` accepts a `Trajectory`, `tick0`, `tick1`, and `tick_hz`,
and returns:

```json
{
  "entity": 1,
  "tick0": 0,
  "tick1": 1,
  "start": { "...": "Transform" },
  "end": { "...": "Transform" },
  "velocity": { "x": 0.0, "y": 0.0, "z": 240.0 },
  "samples": 2
}
```

This lets an agent ask "how fast was it moving when it tunneled?" without
reimplementing interpolation.
