//! `trit-scan` CLI: world JSON in, report JSON out.

use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::process::ExitCode;
use std::time::Instant;
use trit_scan_core::{Collider, ScanConfig, Shape, Sphere, Vec3, WorldSnapshot, scan};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return ExitCode::SUCCESS;
    }
    if args[0] == "--version" || args[0] == "-V" {
        println!("trit-scan {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if args[0] == "bench" {
        return run_bench(&args[1..]);
    }
    if args[0] != "scan" {
        eprintln!("unknown command: {}", args[0]);
        print_help();
        return ExitCode::from(2);
    }

    let mut input: Option<String> = None;
    let mut output: Option<String> = None;
    let mut config_path: Option<String> = None;
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--input" | "-i" => {
                index += 1;
                input = args.get(index).cloned();
            }
            "--output" | "-o" => {
                index += 1;
                output = args.get(index).cloned();
            }
            "--config" | "-c" => {
                index += 1;
                config_path = args.get(index).cloned();
            }
            other => {
                eprintln!("unknown argument: {other}");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }

    let world_json = match input.as_deref() {
        Some("-") | None => read_stdin(),
        Some(path) => fs::read_to_string(path),
    };
    let world_json = match world_json {
        Ok(text) => text,
        Err(error) => {
            eprintln!("failed to read world: {error}");
            return ExitCode::from(2);
        }
    };

    let world: WorldSnapshot = match serde_json::from_str(&world_json) {
        Ok(world) => world,
        Err(error) => {
            eprintln!("failed to parse world JSON: {error}");
            return ExitCode::from(2);
        }
    };

    let config = match config_path {
        Some(path) => match fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| serde_json::from_str::<ScanConfig>(&text).map_err(|e| e.to_string()))
        {
            Ok(config) => config,
            Err(error) => {
                eprintln!("failed to parse config: {error}");
                return ExitCode::from(2);
            }
        },
        None => ScanConfig::default(),
    };

    let report = scan(&world, &config);
    let report_json = match serde_json::to_string_pretty(&report) {
        Ok(json) => json,
        Err(error) => {
            eprintln!("failed to serialize report: {error}");
            return ExitCode::from(3);
        }
    };

    match output.as_deref() {
        Some("-") | None => {
            println!("{report_json}");
        }
        Some(path) => {
            if let Err(error) = fs::write(path, report_json) {
                eprintln!("failed to write report: {error}");
                return ExitCode::from(3);
            }
        }
    }

    match report.verdict {
        trit_scan_core::Verdict::Pass => ExitCode::SUCCESS,
        trit_scan_core::Verdict::Fail => ExitCode::from(1),
        trit_scan_core::Verdict::Unknown => ExitCode::from(4),
    }
}

fn read_stdin() -> io::Result<String> {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text)?;
    Ok(text)
}

fn run_bench(args: &[String]) -> ExitCode {
    let mut count = 10_000usize;
    let mut radius = 0.001f64;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--colliders" => {
                index += 1;
                let Some(value) = args.get(index).and_then(|v| v.parse().ok()) else {
                    eprintln!("--colliders expects an integer");
                    return ExitCode::from(2);
                };
                count = value;
            }
            "--radius" => {
                index += 1;
                let Some(value) = args.get(index).and_then(|v| v.parse().ok()) else {
                    eprintln!("--radius expects a number");
                    return ExitCode::from(2);
                };
                radius = value;
            }
            other => {
                eprintln!("unknown bench argument: {other}");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }
    count = count.min(200_000);

    let side = if count == 0 {
        1
    } else {
        (count as f64).cbrt().ceil() as usize
    };
    let spacing = (radius * 4.0).max(0.01);
    let mut colliders = Vec::with_capacity(count);
    for i in 0..count {
        let x = (i % side) as f64 * spacing;
        let y = ((i / side) % side) as f64 * spacing;
        let z = (i / (side * side)) as f64 * spacing;
        colliders.push(Collider::new(
            i as u64 + 1,
            Shape::Sphere(Sphere {
                center: Vec3::new(x, y, z),
                radius,
            }),
        ));
    }
    let world = WorldSnapshot {
        adapter: "bench".into(),
        tick: 0,
        colliders,
        trajectories: Vec::new(),
    };

    let start = Instant::now();
    let report = scan(&world, &ScanConfig::default());
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let output = serde_json::json!({
        "colliders": count,
        "radius": radius,
        "spacing": spacing,
        "milliseconds": elapsed_ms,
        "verdict": report.verdict,
        "candidate_pairs": report.stats.candidate_pairs,
        "narrow_tests": report.stats.narrow_tests,
        "broadphase_nodes": report.stats.broadphase_nodes,
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&output).unwrap_or_else(|_| "{}".into())
    );
    ExitCode::SUCCESS
}

fn print_help() {
    let mut stderr = io::stderr();
    let _ = writeln!(
        stderr,
        "trit-scan {}\n\nUsage:\n  trit-scan scan --input <world.json> [--config <config.json>] [--output <report.json>]\n  trit-scan bench [--colliders <n>] [--radius <r>]\n  cat world.json | trit-scan scan\n\nExit codes:\n  0 = Pass\n  1 = Fail\n  2 = usage / parse error\n  3 = output error\n  4 = Unknown (insufficient evidence)",
        env!("CARGO_PKG_VERSION")
    );
}
