//! Swept / continuous queries.
//!
//! v0.1 implements analytic swept sphere-vs-AABB/OBB and conservative
//! advancement for capsule-vs-AABB/OBB. The result is conservative: a hit is
//! never dropped, but a caller should still re-run narrowphase at the reported
//! TOI to reject AABB-level false positives.

use crate::contact::Contact;
use crate::math::{Aabb, EPS, Vec3};
use crate::shape::{Capsule, Obb, Shape, Sphere};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SweepHit {
    pub toi: f64,
    pub contact: Contact,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SweepConfig {
    pub max_iterations: u32,
    pub min_advance: f64,
}

impl SweepConfig {
    pub fn conservative() -> Self {
        Self {
            max_iterations: 64,
            min_advance: 1.0e-6,
        }
    }
}

pub fn sweep_sphere_aabb(
    center: Vec3,
    radius: f64,
    velocity: Vec3,
    aabb: &Aabb,
    dt: f64,
) -> Option<SweepHit> {
    if dt <= 0.0 || radius <= EPS {
        return None;
    }
    if velocity.length_sq() <= EPS * EPS {
        // Static overlap at t=0.
        let shape = Shape::Sphere(Sphere { center, radius });
        let target = Shape::Aabb(*aabb);
        return match crate::narrow::detect(&shape, &target) {
            crate::narrow::NarrowResult::Contact(contact) => Some(SweepHit {
                toi: 0.0,
                contact: contact.with_toi(0.0),
            }),
            _ => None,
        };
    }

    let expanded = aabb.expand(radius);
    let dir = velocity * dt;
    let mut t_min = 0.0_f64;
    let mut t_max = 1.0_f64;
    let mut entry_axis = 0usize;
    let mut entry_sign = 1.0;

    for axis in 0..3 {
        let origin = center.component(axis);
        let d = dir.component(axis);
        let min = expanded.min.component(axis);
        let max = expanded.max.component(axis);
        if d.abs() <= EPS {
            if origin < min || origin > max {
                return None;
            }
            continue;
        }
        let mut t1 = (min - origin) / d;
        let mut t2 = (max - origin) / d;
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        if t1 > t_min {
            t_min = t1;
            entry_axis = axis;
            entry_sign = if d > 0.0 { -1.0 } else { 1.0 };
        }
        t_max = t_max.min(t2);
        if t_min > t_max {
            return None;
        }
    }

    if t_min > 1.0 || t_max < 0.0 {
        return None;
    }
    let toi = t_min.max(0.0);
    let center_at_hit = center + velocity * (toi * dt);
    let mut normal = Vec3::ZERO;
    normal.set_component(entry_axis, entry_sign);
    // Normal points from the sphere to the AABB.
    Some(SweepHit {
        toi,
        contact: Contact::new(
            0.0,
            normal,
            center_at_hit + normal * radius,
            center_at_hit + normal * radius,
        )
        .with_toi(toi),
    })
}

pub fn sweep_sphere_obb(
    center: Vec3,
    radius: f64,
    velocity: Vec3,
    obb: &Obb,
    dt: f64,
) -> Option<SweepHit> {
    let local_center = obb_to_local(obb, center);
    let local_velocity = Vec3::new(
        velocity.dot(obb.axes[0]),
        velocity.dot(obb.axes[1]),
        velocity.dot(obb.axes[2]),
    );
    let local_aabb = Aabb::from_center_half(Vec3::ZERO, obb.half_extents);
    let hit = sweep_sphere_aabb(local_center, radius, local_velocity, &local_aabb, dt)?;
    let local_normal = hit.contact.normal;
    let world_normal = obb_dir_to_world(obb, local_normal);
    Some(SweepHit {
        toi: hit.toi,
        contact: Contact::new(
            hit.contact.depth,
            world_normal,
            center + velocity * (hit.toi * dt) + world_normal * radius,
            center + velocity * (hit.toi * dt) + world_normal * radius,
        )
        .with_toi(hit.toi),
    })
}

pub fn sweep_capsule_aabb(
    capsule: &Capsule,
    velocity: Vec3,
    aabb: &Aabb,
    dt: f64,
    config: SweepConfig,
) -> Option<SweepHit> {
    if dt <= 0.0 || capsule.radius <= EPS {
        return None;
    }
    let speed = velocity.length();
    if speed <= EPS {
        let shape = Shape::Capsule(*capsule);
        let target = Shape::Aabb(*aabb);
        return match crate::narrow::detect(&shape, &target) {
            crate::narrow::NarrowResult::Contact(contact) => Some(SweepHit {
                toi: 0.0,
                contact: contact.with_toi(0.0),
            }),
            _ => None,
        };
    }

    let mut t = 0.0_f64;
    for _ in 0..config.max_iterations.max(1) {
        let current = Capsule {
            a: capsule.a + velocity * (t * dt),
            b: capsule.b + velocity * (t * dt),
            radius: capsule.radius,
        };
        let (point, closest) = closest_segment_aabb(current.a, current.b, aabb);
        let delta = closest - point;
        let distance = delta.length();
        let gap = distance - capsule.radius;
        if gap <= EPS {
            let normal = if distance > EPS {
                delta / distance
            } else {
                Vec3::new(1.0, 0.0, 0.0)
            };
            return Some(SweepHit {
                toi: t,
                contact: Contact::new(
                    (-gap).max(0.0),
                    normal,
                    point + normal * capsule.radius,
                    closest,
                )
                .with_toi(t),
            });
        }
        let advance = (gap / speed).max(config.min_advance);
        t += advance;
        if t > 1.0 {
            return None;
        }
    }
    None
}

pub fn sweep_capsule_obb(
    capsule: &Capsule,
    velocity: Vec3,
    obb: &Obb,
    dt: f64,
    config: SweepConfig,
) -> Option<SweepHit> {
    let a = obb_to_local(obb, capsule.a);
    let b = obb_to_local(obb, capsule.b);
    let local_velocity = Vec3::new(
        velocity.dot(obb.axes[0]),
        velocity.dot(obb.axes[1]),
        velocity.dot(obb.axes[2]),
    );
    let local_capsule = Capsule {
        a,
        b,
        radius: capsule.radius,
    };
    let local_aabb = Aabb::from_center_half(Vec3::ZERO, obb.half_extents);
    let hit = sweep_capsule_aabb(&local_capsule, local_velocity, &local_aabb, dt, config)?;
    let world_normal = obb_dir_to_world(obb, hit.contact.normal);
    let toi = hit.toi;
    Some(SweepHit {
        toi,
        contact: Contact::new(
            hit.contact.depth,
            world_normal,
            hit.contact.point_a,
            hit.contact.point_b,
        )
        .with_toi(toi),
    })
}

/// Sweep a moving shape against a static shape. Only sphere/capsule moving
/// shapes are supported in v0.1; OBB/Obb and triangle targets are conservative
/// AABB targets.
pub fn sweep_shape_shape(
    moving: &Shape,
    velocity: Vec3,
    target: &Shape,
    dt: f64,
    config: SweepConfig,
) -> Option<SweepHit> {
    let target_aabb = target.aabb();
    match moving {
        Shape::Sphere(sphere) => {
            sweep_sphere_aabb(sphere.center, sphere.radius, velocity, &target_aabb, dt)
        }
        Shape::Capsule(capsule) => sweep_capsule_aabb(capsule, velocity, &target_aabb, dt, config),
        _ => None,
    }
}

fn closest_segment_aabb(p0: Vec3, p1: Vec3, aabb: &Aabb) -> (Vec3, Vec3) {
    let mut low = 0.0;
    let mut high = 1.0;
    for _ in 0..80 {
        let third = (high - low) / 3.0;
        let t1 = low + third;
        let t2 = high - third;
        let f1 = aabb_distance_squared(p0.lerp(p1, t1), aabb);
        let f2 = aabb_distance_squared(p0.lerp(p1, t2), aabb);
        if f1 < f2 {
            high = t2;
        } else {
            low = t1;
        }
    }
    let t = (low + high) * 0.5;
    let point = p0.lerp(p1, t);
    (point, clamp_to_aabb(point, aabb))
}

fn aabb_distance_squared(point: Vec3, aabb: &Aabb) -> f64 {
    let closest = clamp_to_aabb(point, aabb);
    (point - closest).length_sq()
}

fn clamp_to_aabb(point: Vec3, aabb: &Aabb) -> Vec3 {
    Vec3::new(
        point.x.clamp(aabb.min.x, aabb.max.x),
        point.y.clamp(aabb.min.y, aabb.max.y),
        point.z.clamp(aabb.min.z, aabb.max.z),
    )
}

fn obb_to_local(obb: &Obb, point: Vec3) -> Vec3 {
    let delta = point - obb.center;
    Vec3::new(
        delta.dot(obb.axes[0]),
        delta.dot(obb.axes[1]),
        delta.dot(obb.axes[2]),
    )
}

fn obb_dir_to_world(obb: &Obb, local: Vec3) -> Vec3 {
    obb.axes[0] * local.x + obb.axes[1] * local.y + obb.axes[2] * local.z
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_sphere_does_not_tunnel_through_thin_wall() {
        let wall = Aabb::new(Vec3::new(-1.0, -1.0, -0.1), Vec3::new(1.0, 1.0, 0.1));
        let hit = sweep_sphere_aabb(
            Vec3::new(0.0, 0.0, -2.0),
            0.1,
            Vec3::new(0.0, 0.0, 4.0),
            &wall,
            1.0,
        );
        assert!(hit.is_some());
    }

    #[test]
    fn slow_sphere_stops_before_wall() {
        let wall = Aabb::new(Vec3::new(-1.0, -1.0, -0.1), Vec3::new(1.0, 1.0, 0.1));
        let hit = sweep_sphere_aabb(
            Vec3::new(0.0, 0.0, -2.0),
            0.1,
            Vec3::new(0.0, 0.0, 1.0),
            &wall,
            1.0,
        );
        assert_eq!(hit, None);
    }
}
