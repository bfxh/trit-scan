use trit_scan_core::{
    ScanConfig, SignalKind, Trajectory, TrajectorySample, Transform, Vec3, Verdict, WorldSnapshot,
    scan,
};

const STATIC_WORLD: &str = include_str!("../../../examples/world-static-overlap.json");
const TUNNEL_WORLD: &str = include_str!("../../../examples/world-tunnel.json");

#[test]
fn static_example_reports_contact_begin() {
    let world: WorldSnapshot = serde_json::from_str(STATIC_WORLD).expect("world json");
    let report = scan(&world, &ScanConfig::default());
    assert_eq!(report.verdict, Verdict::Fail);
    assert_eq!(report.stats.candidate_pairs, 1);
    assert!(
        report
            .signals
            .iter()
            .any(|signal| signal.kind == SignalKind::ContactBegin)
    );
    assert!(report.signals.iter().any(|signal| signal.depth > 0.4));
}

#[test]
fn tunnel_example_reports_tunnel_with_toi() {
    let world: WorldSnapshot = serde_json::from_str(TUNNEL_WORLD).expect("world json");
    let report = scan(&world, &ScanConfig::default());
    assert_eq!(report.verdict, Verdict::Fail);
    let tunnel = report
        .signals
        .iter()
        .find(|signal| signal.kind == SignalKind::Tunnel)
        .expect("tunnel signal");
    assert!(tunnel.toi.is_some());
    assert!(tunnel.depth > 0.0);
}

#[test]
fn canonical_hash_ignores_collider_order() {
    let world: WorldSnapshot = serde_json::from_str(STATIC_WORLD).expect("world json");
    let mut reversed = world.clone();
    reversed.colliders.reverse();
    assert_eq!(world.stable_hash(), reversed.stable_hash());
}

#[test]
fn unsupported_shape_is_unknown_not_pass() {
    let mut world = WorldSnapshot {
        adapter: "test".into(),
        tick: 0,
        colliders: Vec::new(),
        trajectories: Vec::new(),
    };
    world.colliders = vec![
        trit_scan_core::Collider::new(
            1,
            trit_scan_core::Shape::Triangle(trit_scan_core::Triangle {
                a: Vec3::new(0.0, 0.0, 0.0),
                b: Vec3::new(1.0, 0.0, 0.0),
                c: Vec3::new(0.0, 1.0, 0.0),
            }),
        ),
        trit_scan_core::Collider::new(
            2,
            trit_scan_core::Shape::Capsule(trit_scan_core::Capsule {
                a: Vec3::new(0.0, 0.0, -1.0),
                b: Vec3::new(0.0, 0.0, 1.0),
                radius: 0.2,
            }),
        ),
    ];
    let report = scan(&world, &ScanConfig::default());
    assert_eq!(report.verdict, Verdict::Unknown);
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding.verdict == Verdict::Unknown)
    );
}

#[test]
fn trajectory_velocity_is_per_second() {
    let trajectory = Trajectory {
        entity: 1,
        samples: vec![
            TrajectorySample {
                tick: 0,
                transform: Transform::new(
                    Vec3::new(0.0, 0.0, -2.0),
                    [0.0, 0.0, 0.0, 1.0],
                    Vec3::splat(1.0),
                ),
            },
            TrajectorySample {
                tick: 1,
                transform: Transform::new(
                    Vec3::new(0.0, 0.0, 2.0),
                    [0.0, 0.0, 0.0, 1.0],
                    Vec3::splat(1.0),
                ),
            },
        ],
    };
    let velocity = trajectory.velocity(0.0, 1.0, 60.0).expect("velocity");
    assert!((velocity.z - 240.0).abs() < 1.0e-9);
}
