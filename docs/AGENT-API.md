# Agent API

`trit-scan-agent` is a line-delimited JSON-RPC 2.0 adapter over stdio. It is
the stable contract for agents and tools. It is intentionally not MCP-specific; a
future MCP server can wrap it.

## Protocol

- One JSON object per line on stdin.
- One JSON response per line on stdout.
- Errors never go to stdout; logs must go to stderr.
- `id` is echoed; a notification without `id` is not supported in v0.1.

## Methods

### `hello`

Request:

```json
{"jsonrpc":"2.0","id":1,"method":"hello"}
```

Response:

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "result": {
    "protocol": "trit-scan.agent/1",
    "version": "0.1.0",
    "features": ["bvh","sphere","capsule","obb","aabb","triangle-sphere","sweep","trajectories","signals"],
    "verdicts": ["Pass","Fail","Unknown"],
    "unknown_is_not_pass": true
  }
}
```

### `scan`

Params:

```json
{
  "world": { "...": "WorldSnapshot" },
  "config": { "...": "ScanConfig (optional)" }
}
```

Response: `ScanReport` (same as CLI).

### `sweep`

Same params as `scan`, but forces `enable_sweep = true`. Useful for a
trajectory-only pass.

### `trajectory.query`

Params:

```json
{
  "trajectory": { "...": "Trajectory" },
  "tick0": 0,
  "tick1": 1,
  "tick_hz": 60.0
}
```

Response:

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

## Errors

JSON-RPC error object:

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "error": {
    "code": -32602,
    "message": "world: missing field `tick` at line 1 column 42"
  }
}
```

| Code | Meaning |
|---|---|
| `-32700` | parse error |
| `-32600` | invalid request |
| `-32601` | method not found |
| `-32602` | invalid params / world / config |
| `-32603` | internal error (panic caught at FFI; agent does not panic) |

## Stability

- Protocol string: `trit-scan.agent/1`.
- Additive fields are allowed.
- Removing/renaming a field, changing verdict semantics, or changing the
  meaning of `Unknown` requires a new protocol string.
- The report `snapshot_hash` is stable for a canonical world; it is the
  regression anchor.
- `version` is the crate version; agents should read `protocol`, not parse
  `version` for compatibility.

## Why JSON-RPC over stdio

- No network dependency; works on a developer machine and in CI.
- Easy to wrap as MCP, HTTP, or a subprocess.
- One line per message; no framing ambiguity.
- Agent can be replaced by a mock that returns the same JSON.

## Example session

```bash
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"hello"}' \
  '{"jsonrpc":"2.0","id":2,"method":"scan","params":{"world":{"adapter":"x","tick":0,"colliders":[],"trajectories":[]}}}' \
  | cargo run -q -p trit-scan-agent
```

## Contract for dependent agents

The downstream agent should:

1. call `hello` and check `protocol == "trit-scan.agent/1"`;
2. call `scan` with a canonical `WorldSnapshot`;
3. branch on `result.verdict`:
   - `Pass`: safe to proceed (subject to its own policy);
   - `Fail`: use findings/signals to localize and repair;
   - `Unknown`: request supported geometry or more evidence; never assume
     safe;
4. persist `snapshot_hash` with the result for replay/regression;
5. treat `Tunnel` as a failure even if endpoints are separated.
