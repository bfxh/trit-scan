//! `trit-scan-core`: fast clipping / penetration scanner.
//!
//! Design goals:
//! - **Fast first pass**: BVH broadphase + narrowphase for sphere/capsule/box/triangle.
//! - **No tunneling**: swept sphere/capsule against AABB/OBB; trajectory-driven.
//! - **Honest verdicts**: unsupported geometry is `Unknown`, never `Pass`.
//! - **Agent-ready**: deterministic findings + structured signals + trajectories.
//!
//! This crate is intentionally standalone. It has no engine, renderer, MCP, or
//! `wgpu` dependency. Adapters live in the consuming repository.

#![forbid(unsafe_code)]

pub mod broadphase;
pub mod collider;
pub mod contact;
pub mod math;
pub mod narrow;
pub mod scan;
pub mod shape;
pub mod signal;
pub mod sweep;
pub mod trajectory;
pub mod verdict;

pub use broadphase::Bvh;
pub use collider::Collider;
pub use contact::Contact;
pub use math::{Aabb, Transform, Vec3};
pub use narrow::{NarrowResult, closest_point_on_triangle, detect};
pub use scan::{Finding, ScanConfig, ScanReport, ScanStats, WorldSnapshot, scan};
pub use shape::{Capsule, Obb, Shape, ShapeError, Sphere, Triangle};
pub use signal::{Severity, Signal, SignalBus, SignalKind};
pub use sweep::{
    SweepConfig, SweepHit, sweep_capsule_aabb, sweep_capsule_obb, sweep_shape_shape,
    sweep_sphere_aabb, sweep_sphere_obb,
};
pub use trajectory::{Trajectory, TrajectoryBuffer, TrajectorySample};
pub use verdict::Verdict;
