//! Line-delimited JSON-RPC 2.0 agent adapter over stdio.
//!
//! Methods:
//! - `hello` -> capabilities
//! - `scan` -> full scan report
//! - `sweep` -> scan with `enable_sweep = true`
//! - `trajectory.query` -> sample/velocity at a tick
//!
//! This is the stable agent contract. It deliberately accepts/returns plain
//! JSON, never engine-specific types.

use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use trit_scan_core::{ScanConfig, Trajectory, WorldSnapshot, scan};

fn main() -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let response = handle_line(&line);
        writeln!(out, "{}", response)?;
        out.flush()?;
    }
    Ok(())
}

fn handle_line(line: &str) -> Value {
    let request: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(error) => return error_response(Value::Null, -32700, format!("parse error: {error}")),
    };
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let method = match request.get("method").and_then(Value::as_str) {
        Some(method) => method,
        None => return error_response(id, -32600, "missing method".to_string()),
    };
    let params = request.get("params").cloned().unwrap_or(Value::Null);

    let result = match method {
        "hello" => Ok(json!({
            "protocol": "trit-scan.agent/1",
            "version": env!("CARGO_PKG_VERSION"),
            "features": ["bvh", "sphere", "capsule", "obb", "aabb", "triangle-sphere", "sweep", "trajectories", "signals"],
            "verdicts": ["Pass", "Fail", "Unknown"],
            "unknown_is_not_pass": true,
        })),
        "scan" => scan_method(&params, false),
        "sweep" => scan_method(&params, true),
        "trajectory.query" => trajectory_query(&params),
        other => return error_response(id, -32601, format!("method not found: {other}")),
    };

    match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(error) => error_response(id, -32602, error),
    }
}

fn scan_method(params: &Value, force_sweep: bool) -> Result<Value, String> {
    let world_value = params
        .get("world")
        .ok_or_else(|| "missing params.world".to_string())?;
    let world: WorldSnapshot =
        serde_json::from_value(world_value.clone()).map_err(|e| format!("world: {e}"))?;
    let mut config: ScanConfig = match params.get("config") {
        Some(value) if !value.is_null() => {
            serde_json::from_value(value.clone()).map_err(|e| format!("config: {e}"))?
        }
        _ => ScanConfig::default(),
    };
    if force_sweep {
        config.enable_sweep = true;
    }
    let report = scan(&world, &config);
    serde_json::to_value(report).map_err(|e| format!("report: {e}"))
}

fn trajectory_query(params: &Value) -> Result<Value, String> {
    let trajectory_value = params
        .get("trajectory")
        .ok_or_else(|| "missing params.trajectory".to_string())?;
    let trajectory: Trajectory =
        serde_json::from_value(trajectory_value.clone()).map_err(|e| format!("trajectory: {e}"))?;
    let tick0 = params
        .get("tick0")
        .and_then(Value::as_f64)
        .ok_or_else(|| "missing params.tick0".to_string())?;
    let tick1 = params.get("tick1").and_then(Value::as_f64).unwrap_or(tick0);
    let tick_hz = params
        .get("tick_hz")
        .and_then(Value::as_f64)
        .unwrap_or(60.0);
    let start = trajectory
        .sample_at(tick0)
        .ok_or_else(|| "trajectory has no samples".to_string())?;
    let end = trajectory
        .sample_at(tick1)
        .ok_or_else(|| "trajectory has no samples".to_string())?;
    let velocity = trajectory.velocity(tick0, tick1, tick_hz);
    Ok(json!({
        "entity": trajectory.entity,
        "tick0": tick0,
        "tick1": tick1,
        "start": start,
        "end": end,
        "velocity": velocity,
        "samples": trajectory.samples.len(),
    }))
}

fn error_response(id: Value, code: i64, message: String) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}
