# Signals

Signals are the machine-readable event stream produced by a scan. They are
designed for agents and tools: stable field names, explicit verdicts, no prose
that must be parsed.

## Shape

```json
{
  "id": 7,
  "tick": 1,
  "kind": "Tunnel",
  "severity": "High",
  "verdict": "Fail",
  "entities": [1, 2],
  "depth": 0.000004,
  "normal": { "x": 0.0, "y": 0.0, "z": 1.0 },
  "point_a": { "x": 0.0, "y": 0.0, "z": -0.099996 },
  "point_b": { "x": 0.0, "y": 0.0, "z": -0.1 },
  "toi": 0.45,
  "evidence": "toi=0.450000; depth=0.000004; normal=(0.0000,0.0000,1.0000)"
}
```

| Field | Meaning |
|---|---|
| `id` | monotonic within a scan |
| `tick` | tick the signal belongs to |
| `kind` | `ContactBegin`, `ContactPersist`, `ContactEnd`, `Tunnel`, `Unknown`, `BroadphaseStats`, `ScanFinding`, `TrajectorySample` |
| `severity` | `Low`, `Medium`, `High`, `Critical` |
| `verdict` | `Pass`, `Fail`, `Unknown` |
| `entities` | pair or single entity |
| `depth` | penetration depth; `null` for non-contact signals |
| `normal` | A -> B normal; `null` for non-contact signals |
| `point_a`, `point_b` | witness points; `null` for non-contact signals |
| `toi` | normalized time-of-impact for swept contacts; `null` otherwise |
| `evidence` | human-readable deterministic string |

## Kinds

### `ContactBegin`

A discrete penetration was found at this tick. The pair was not known to be
overlapping in the previous tick (v0.1 emits `ContactBegin` for every discrete
finding; pair cache in M1 will distinguish begin/persist).

### `ContactPersist`

Same pair still overlapping since the previous tick. Reserved for M1.

### `ContactEnd`

Same pair no longer overlapping. Reserved for M1.

### `Tunnel`

Endpoints are separated, but a swept query found a contact between ticks. This
is the high-speed / thin-wall case. `toi` is set. Severity is at least `High`.

### `Unknown`

Unsupported geometry, invalid transform, non-finite value, or budget exceeded.
`evidence` carries the reason. `Unknown` is never converted to `Pass`.

### `BroadphaseStats`

Diagnostics: collider count, candidate pair count, node count. Not a failure.

### `ScanFinding`

Aggregate finding for a rule, with `rule_id` and `message` in `evidence`.

### `TrajectorySample`

Optional export of a sample for replay/debug. Not emitted by default.

## Ordering

Signals are ordered by:

```text
(tick, kind_rank, entity_a, entity_b, id)
```

`kind_rank`:

```text
Unknown = 0
Tunnel = 1
ScanFinding = 2
ContactBegin = 3
ContactPersist = 4
ContactEnd = 5
TrajectorySample = 6
BroadphaseStats = 7
```

The order is deterministic. It must not depend on hash-map iteration, thread
completion order, or pointer addresses.

## Bounded bus

`SignalBus` has a capacity (default 4096). When full:

1. drop the oldest low-value signal (`ContactPersist`, `ContactEnd`,
   `TrajectorySample`, `BroadphaseStats`);
2. otherwise drop the oldest signal.

The policy must never drop a **new** `Unknown` or `Tunnel` while a low-value
signal is still present.

This is a policy, not a mathematical guarantee. If a scan produces more
signals than capacity, the report is still valid but incomplete; `stats` and
the `truncated` flag (M1) will say so. Do not treat an empty signal list as
proof of safety unless `verdict == Pass`.

## Consuming signals

An agent should:

1. read `report.verdict` first;
2. for `Fail`, read findings and signals to localize;
3. for `Unknown`, request more data or a supported shape; do not plan as if
   safe;
4. for `Pass`, optionally consume `BroadphaseStats` for telemetry;
5. correlate `Tunnel` with `TrajectorySample`s around `tick`.

## Schema

See `schemas/signal.schema.json`. Field names are stable for
`trit-scan.agent/1`. Additive fields are allowed; removing or renaming a field
requires a new protocol version.
