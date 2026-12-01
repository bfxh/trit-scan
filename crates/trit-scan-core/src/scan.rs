//! World snapshot, scan configuration, findings, and the scan driver.

use crate::broadphase::Bvh;
use crate::collider::Collider;
use crate::contact::Contact;
use crate::narrow::{NarrowResult, detect};
use crate::shape::{Shape, ShapeError};
use crate::signal::{Severity, Signal, SignalBus, SignalKind};
use crate::sweep::{SweepConfig, sweep_shape_shape};
use crate::trajectory::Trajectory;
use crate::verdict::Verdict;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub adapter: String,
    pub tick: u64,
    pub colliders: Vec<Collider>,
    pub trajectories: Vec<Trajectory>,
}

impl WorldSnapshot {
    pub fn new(adapter: impl Into<String>) -> Self {
        Self {
            adapter: adapter.into(),
            tick: 0,
            colliders: Vec::new(),
            trajectories: Vec::new(),
        }
    }

    pub fn canonicalize(&mut self) {
        self.colliders.sort_by(|a, b| {
            a.entity
                .cmp(&b.entity)
                .then_with(|| a.layer.cmp(&b.layer))
                .then_with(|| a.mask.cmp(&b.mask))
                .then_with(|| a.shape.kind_name().cmp(b.shape.kind_name()))
        });
        for collider in &mut self.colliders {
            if let Ok(transform) = collider.transform.normalized() {
                collider.transform = transform;
            }
        }
        self.trajectories
            .sort_by_key(|trajectory| trajectory.entity);
        for trajectory in &mut self.trajectories {
            trajectory.samples.sort_by_key(|sample| sample.tick);
        }
    }

    pub fn canonicalized(mut self) -> Self {
        self.canonicalize();
        self
    }

    pub fn stable_hash(&self) -> String {
        self.clone().canonicalized().hash_canonical()
    }

    fn hash_canonical(&self) -> String {
        let bytes = serde_json::to_vec(self).unwrap_or_default();
        blake3::hash(&bytes).to_hex().to_string()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScanConfig {
    pub epsilon: f64,
    pub warning_depth: f64,
    pub critical_depth: f64,
    pub include_triggers: bool,
    pub enable_sweep: bool,
    pub max_pairs: usize,
    pub tick_hz: f64,
    pub signal_capacity: usize,
}

impl Default for ScanConfig {
    fn default() -> Self {
        Self {
            epsilon: 1.0e-4,
            warning_depth: 0.05,
            critical_depth: 0.5,
            include_triggers: false,
            enable_sweep: true,
            max_pairs: 1_000_000,
            tick_hz: 60.0,
            signal_capacity: 4096,
        }
    }
}

impl ScanConfig {
    fn severity(&self, depth: f64) -> Severity {
        if depth >= self.critical_depth {
            Severity::Critical
        } else if depth >= self.warning_depth {
            Severity::High
        } else {
            Severity::Medium
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub rule_id: String,
    pub severity: Severity,
    pub verdict: Verdict,
    pub target: Option<u64>,
    pub message: String,
    pub evidence: String,
}

impl Finding {
    pub fn fail(
        rule_id: impl Into<String>,
        severity: Severity,
        target: Option<u64>,
        message: impl Into<String>,
        evidence: impl Into<String>,
    ) -> Self {
        Self {
            rule_id: rule_id.into(),
            severity,
            verdict: Verdict::Fail,
            target,
            message: message.into(),
            evidence: evidence.into(),
        }
    }

    pub fn unknown(
        rule_id: impl Into<String>,
        severity: Severity,
        target: Option<u64>,
        message: impl Into<String>,
        evidence: impl Into<String>,
    ) -> Self {
        Self {
            rule_id: rule_id.into(),
            severity,
            verdict: Verdict::Unknown,
            target,
            message: message.into(),
            evidence: evidence.into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScanStats {
    pub colliders: usize,
    pub trajectories: usize,
    pub candidate_pairs: usize,
    pub narrow_tests: usize,
    pub broadphase_nodes: usize,
    pub sweep_tests: usize,
    pub unknown_count: usize,
    pub fail_count: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScanReport {
    pub snapshot_hash: String,
    pub verdict: Verdict,
    pub findings: Vec<Finding>,
    pub signals: Vec<Signal>,
    pub stats: ScanStats,
}

pub fn scan(snapshot: &WorldSnapshot, config: &ScanConfig) -> ScanReport {
    let canonical = snapshot.clone().canonicalized();
    let snapshot_hash = canonical.hash_canonical();
    let mut findings = Vec::new();
    let mut bus = SignalBus::new(config.signal_capacity);
    let mut stats = ScanStats {
        colliders: canonical.colliders.len(),
        trajectories: canonical.trajectories.len(),
        ..ScanStats::default()
    };

    let mut prepared: Vec<Prepared> = Vec::new();
    for (index, collider) in canonical.colliders.iter().enumerate() {
        if !collider.enabled {
            continue;
        }
        if collider.is_trigger && !config.include_triggers {
            continue;
        }
        match collider.world_shape() {
            Ok(shape) if shape.is_valid() => prepared.push(Prepared {
                index,
                shape,
                aabb: shape.aabb(),
            }),
            Ok(_) => {
                let finding = Finding::unknown(
                    "capability.invalid_shape",
                    Severity::Medium,
                    Some(collider.entity),
                    format!(
                        "collider on entity {} has an invalid shape",
                        collider.entity
                    ),
                    "world shape failed validation",
                );
                stats.unknown_count += 1;
                bus.emit(Signal::unknown(
                    bus.next_id,
                    canonical.tick,
                    collider.entity,
                    0,
                    "invalid shape",
                ));
                findings.push(finding);
            }
            Err(error) => {
                let finding = Finding::unknown(
                    "capability.shape_error",
                    Severity::Medium,
                    Some(collider.entity),
                    format!(
                        "collider on entity {} could not be resolved to world space",
                        collider.entity
                    ),
                    error.as_str(),
                );
                stats.unknown_count += 1;
                bus.emit(Signal::unknown(
                    bus.next_id,
                    canonical.tick,
                    collider.entity,
                    0,
                    error.as_str(),
                ));
                findings.push(finding);
            }
        }
    }

    let aabbs: Vec<_> = prepared.iter().map(|p| p.aabb).collect();
    let bvh = Bvh::build(&aabbs);
    stats.broadphase_nodes = bvh.node_count();
    let pairs = bvh.query_pairs();
    stats.candidate_pairs = pairs.len();

    if pairs.len() > config.max_pairs {
        let finding = Finding::unknown(
            "budget.candidate_pairs",
            Severity::High,
            None,
            "broadphase candidate budget exceeded",
            format!(
                "{} candidate pairs exceed max_pairs {}; scan is inconclusive",
                pairs.len(),
                config.max_pairs
            ),
        );
        stats.unknown_count += 1;
        bus.emit(Signal::unknown(
            bus.next_id,
            canonical.tick,
            0,
            0,
            "candidate pair budget exceeded",
        ));
        findings.push(finding);
    }

    for &(ai, bi) in pairs.iter().take(config.max_pairs) {
        let a = &canonical.colliders[prepared[ai].index];
        let b = &canonical.colliders[prepared[bi].index];
        if !a.interacts(b) {
            continue;
        }
        stats.narrow_tests += 1;
        match detect(&prepared[ai].shape, &prepared[bi].shape) {
            NarrowResult::Separated => {}
            NarrowResult::Contact(contact) => {
                if contact.depth > config.epsilon.max(0.0) {
                    let severity = config.severity(contact.depth);
                    stats.fail_count += 1;
                    findings.push(Finding::fail(
                        "physics.penetration",
                        severity,
                        Some(a.entity),
                        format!(
                            "penetration between entity {} ({}) and entity {} ({})",
                            a.entity,
                            prepared[ai].shape.kind_name(),
                            b.entity,
                            prepared[bi].shape.kind_name()
                        ),
                        contact_evidence(&contact),
                    ));
                    bus.emit(Signal::contact(
                        bus.next_id,
                        canonical.tick,
                        SignalKind::ContactBegin,
                        severity,
                        a.entity,
                        b.entity,
                        &contact,
                    ));
                }
            }
            NarrowResult::Unsupported(reason) => {
                stats.unknown_count += 1;
                findings.push(Finding::unknown(
                    "capability.narrowphase_unsupported",
                    Severity::Medium,
                    Some(a.entity),
                    format!(
                        "narrowphase unsupported for {} vs {} (entities {} and {})",
                        prepared[ai].shape.kind_name(),
                        prepared[bi].shape.kind_name(),
                        a.entity,
                        b.entity
                    ),
                    reason,
                ));
                bus.emit(Signal::unknown(
                    bus.next_id,
                    canonical.tick,
                    a.entity,
                    b.entity,
                    reason,
                ));
            }
        }
    }

    if config.enable_sweep && canonical.tick > 0 {
        stats.sweep_tests += sweep_trajectories(
            &canonical,
            &prepared,
            config,
            &mut findings,
            &mut bus,
            &mut stats,
        );
    }

    let verdict = findings
        .iter()
        .fold(Verdict::Pass, |acc, finding| acc.and(finding.verdict));
    let mut signals = bus.drain();
    signals.sort_by_key(|signal| signal.ordering_key());

    ScanReport {
        snapshot_hash,
        verdict,
        findings,
        signals,
        stats,
    }
}

fn sweep_trajectories(
    snapshot: &WorldSnapshot,
    prepared: &[Prepared],
    config: &ScanConfig,
    findings: &mut Vec<Finding>,
    bus: &mut SignalBus,
    stats: &mut ScanStats,
) -> usize {
    let mut tests = 0usize;
    let previous_tick = snapshot.tick.saturating_sub(1);
    if previous_tick == snapshot.tick {
        return 0;
    }
    let dt = 1.0 / config.tick_hz.max(1.0e-9);

    for trajectory in &snapshot.trajectories {
        let Some(prev) = trajectory.sample_at(previous_tick as f64) else {
            continue;
        };
        let Some(current) = trajectory.sample_at(snapshot.tick as f64) else {
            continue;
        };
        let Some(collider) = snapshot
            .colliders
            .iter()
            .find(|collider| collider.entity == trajectory.entity)
        else {
            continue;
        };
        if !collider.enabled || (collider.is_trigger && !config.include_triggers) {
            continue;
        }
        let Ok(moving_start) = collider_world_shape_at(collider, &prev) else {
            stats.unknown_count += 1;
            findings.push(Finding::unknown(
                "capability.trajectory_shape",
                Severity::Medium,
                Some(collider.entity),
                "trajectory shape could not be resolved",
                "shape error at previous tick",
            ));
            continue;
        };
        let Ok(moving_end) = collider_world_shape_at(collider, &current) else {
            stats.unknown_count += 1;
            findings.push(Finding::unknown(
                "capability.trajectory_shape",
                Severity::Medium,
                Some(collider.entity),
                "trajectory shape could not be resolved",
                "shape error at current tick",
            ));
            continue;
        };
        let velocity = (current.translation - prev.translation) / dt;

        for target in prepared {
            let target_collider = &snapshot.colliders[target.index];
            if target_collider.entity == collider.entity {
                continue;
            }
            if !collider.interacts(target_collider) {
                continue;
            }
            tests += 1;
            let Some(hit) = sweep_shape_shape(
                &moving_start,
                velocity,
                &target.shape,
                dt,
                SweepConfig::conservative(),
            ) else {
                continue;
            };
            // If either endpoint already overlaps, the discrete scan owns it.
            let start_contact = contact_depth(&moving_start, &target.shape);
            let end_contact = contact_depth(&moving_end, &target.shape);
            if start_contact.is_some() || end_contact.is_some() {
                continue;
            }
            // Reject AABB-level false positives by re-running narrowphase at TOI.
            // Nudge just past the surface: analytic TOI often lands exactly at
            // depth 0, which narrowphase correctly reports as separated.
            let verification_toi = (hit.toi + 1.0e-6).min(1.0);
            let at_toi = translate_shape(&moving_start, velocity * (verification_toi * dt));
            let Some(mut contact) = at_toi.and_then(|shape| contact_at(&shape, &target.shape))
            else {
                continue;
            };
            contact = contact.with_toi(hit.toi);
            stats.fail_count += 1;
            let severity = config.severity(contact.depth.max(0.0)).max(Severity::High);
            findings.push(Finding::fail(
                "sweep.tunnel",
                severity,
                Some(collider.entity),
                format!(
                    "tunneling between entity {} and entity {} between ticks {} and {}",
                    collider.entity, target_collider.entity, previous_tick, snapshot.tick
                ),
                format!("toi={:.6}; {}", hit.toi, contact_evidence(&contact)),
            ));
            bus.emit(Signal::contact(
                bus.next_id,
                snapshot.tick,
                SignalKind::Tunnel,
                severity,
                collider.entity,
                target_collider.entity,
                &contact,
            ));
        }
    }
    tests
}

fn collider_world_shape_at(
    collider: &Collider,
    transform: &crate::math::Transform,
) -> Result<Shape, ShapeError> {
    let shape = collider.shape.transformed(transform)?;
    let offset = transform.apply_dir(collider.local_offset);
    Ok(shape.translated(offset))
}

fn translate_shape(shape: &Shape, delta: crate::math::Vec3) -> Option<Shape> {
    Some(shape.translated(delta))
}

fn contact_depth(a: &Shape, b: &Shape) -> Option<f64> {
    match detect(a, b) {
        NarrowResult::Contact(contact) => Some(contact.depth),
        _ => None,
    }
}

fn contact_at(a: &Shape, b: &Shape) -> Option<Contact> {
    match detect(a, b) {
        NarrowResult::Contact(contact) => Some(contact),
        _ => None,
    }
}

fn contact_evidence(contact: &Contact) -> String {
    format!(
        "depth={:.6}; normal=({:.4},{:.4},{:.4}); point_a=({:.4},{:.4},{:.4}); point_b=({:.4},{:.4},{:.4})",
        contact.depth,
        contact.normal.x,
        contact.normal.y,
        contact.normal.z,
        contact.point_a.x,
        contact.point_a.y,
        contact.point_a.z,
        contact.point_b.x,
        contact.point_b.y,
        contact.point_b.z
    )
}

struct Prepared {
    index: usize,
    shape: Shape,
    aabb: crate::math::Aabb,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Transform, Vec3};
    use crate::shape::{Shape, Sphere};

    fn sphere(entity: u64, center: Vec3, radius: f64) -> Collider {
        Collider::new(entity, Shape::Sphere(Sphere { center, radius }))
    }

    #[test]
    fn detects_static_penetration() {
        let mut world = WorldSnapshot::new("test");
        world.colliders = vec![
            sphere(1, Vec3::ZERO, 1.0),
            sphere(2, Vec3::new(1.5, 0.0, 0.0), 1.0),
        ];
        let report = scan(&world, &ScanConfig::default());
        assert_eq!(report.verdict, Verdict::Fail);
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.rule_id == "physics.penetration")
        );
        assert!(
            report
                .signals
                .iter()
                .any(|s| s.kind == SignalKind::ContactBegin)
        );
    }

    #[test]
    fn separated_world_passes() {
        let mut world = WorldSnapshot::new("test");
        world.colliders = vec![
            sphere(1, Vec3::ZERO, 1.0),
            sphere(2, Vec3::new(3.0, 0.0, 0.0), 1.0),
        ];
        let report = scan(&world, &ScanConfig::default());
        assert_eq!(report.verdict, Verdict::Pass);
    }

    #[test]
    fn detects_tunneling_between_ticks() {
        let mut world = WorldSnapshot::new("test");
        world.tick = 1;
        world.colliders = vec![
            sphere(1, Vec3::ZERO, 0.1).with_transform(Transform::new(
                Vec3::new(0.0, 0.0, 2.0),
                [0.0, 0.0, 0.0, 1.0],
                Vec3::splat(1.0),
            )),
            Collider::new(
                2,
                Shape::Obb(crate::shape::Obb {
                    center: Vec3::ZERO,
                    axes: [
                        Vec3::new(1.0, 0.0, 0.0),
                        Vec3::new(0.0, 1.0, 0.0),
                        Vec3::new(0.0, 0.0, 1.0),
                    ],
                    half_extents: Vec3::new(1.0, 1.0, 0.1),
                }),
            ),
        ];
        let mut trajectory = Trajectory::new(1);
        trajectory.push(crate::trajectory::TrajectorySample {
            tick: 0,
            transform: Transform::new(
                Vec3::new(0.0, 0.0, -2.0),
                [0.0, 0.0, 0.0, 1.0],
                Vec3::splat(1.0),
            ),
        });
        trajectory.push(crate::trajectory::TrajectorySample {
            tick: 1,
            transform: Transform::new(
                Vec3::new(0.0, 0.0, 2.0),
                [0.0, 0.0, 0.0, 1.0],
                Vec3::splat(1.0),
            ),
        });
        world.trajectories = vec![trajectory];
        // Entity 1's world collider is at its local origin; the trajectory
        // drives the sweep. Entity 2 is a thin wall at z=0.
        let report = scan(&world, &ScanConfig::default());
        assert_eq!(report.verdict, Verdict::Fail);
        assert!(report.findings.iter().any(|f| f.rule_id == "sweep.tunnel"));
    }
}
