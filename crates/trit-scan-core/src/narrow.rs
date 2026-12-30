//! Narrowphase: sphere / capsule / OBB / triangle.
//!
//! v0.1 supports the shapes the scanner already had, plus sphere-triangle.
//! Capsule-triangle, mesh-mesh, and general convex GJK/EPA are explicit
//! `Unsupported` results, not silent passes.

use crate::contact::Contact;
use crate::math::{Aabb, EPS, Vec3, closest_on_segment, closest_segment_segment};
use crate::shape::{Capsule, Obb, Shape, Sphere, Triangle};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NarrowResult {
    Separated,
    Contact(Contact),
    Unsupported(&'static str),
}

pub fn detect(a: &Shape, b: &Shape) -> NarrowResult {
    match (a, b) {
        (Shape::Sphere(a), Shape::Sphere(b)) => sphere_sphere(a, b),
        (Shape::Sphere(a), Shape::Capsule(b)) => sphere_capsule(a, b),
        (Shape::Capsule(a), Shape::Sphere(b)) => flip(sphere_capsule(b, a)),
        (Shape::Capsule(a), Shape::Capsule(b)) => capsule_capsule(a, b),
        (Shape::Sphere(a), Shape::Obb(b)) => sphere_obb(a, b),
        (Shape::Obb(a), Shape::Sphere(b)) => flip(sphere_obb(b, a)),
        (Shape::Capsule(a), Shape::Obb(b)) => capsule_obb(a, b),
        (Shape::Obb(a), Shape::Capsule(b)) => flip(capsule_obb(b, a)),
        (Shape::Obb(a), Shape::Obb(b)) => obb_obb(a, b),
        (Shape::Aabb(a), Shape::Aabb(b)) => obb_obb(&aabb_to_obb(*a), &aabb_to_obb(*b)),
        (Shape::Aabb(a), Shape::Obb(b)) => obb_obb(&aabb_to_obb(*a), b),
        (Shape::Obb(a), Shape::Aabb(b)) => obb_obb(a, &aabb_to_obb(*b)),
        (Shape::Aabb(a), Shape::Sphere(b)) => flip(sphere_obb(b, &aabb_to_obb(*a))),
        (Shape::Sphere(a), Shape::Aabb(b)) => sphere_obb(a, &aabb_to_obb(*b)),
        (Shape::Aabb(a), Shape::Capsule(b)) => flip(capsule_obb(b, &aabb_to_obb(*a))),
        (Shape::Capsule(a), Shape::Aabb(b)) => capsule_obb(a, &aabb_to_obb(*b)),
        (Shape::Sphere(a), Shape::Triangle(b)) => sphere_triangle(a, b),
        (Shape::Triangle(a), Shape::Sphere(b)) => flip(sphere_triangle(b, a)),
        (Shape::Triangle(_), _) | (_, Shape::Triangle(_)) => {
            NarrowResult::Unsupported("triangle narrowphase is only implemented for sphere")
        }
    }
}

fn flip(result: NarrowResult) -> NarrowResult {
    match result {
        NarrowResult::Separated => NarrowResult::Separated,
        NarrowResult::Unsupported(reason) => NarrowResult::Unsupported(reason),
        NarrowResult::Contact(contact) => NarrowResult::Contact(Contact {
            depth: contact.depth,
            normal: -contact.normal,
            point_a: contact.point_b,
            point_b: contact.point_a,
            toi: contact.toi,
        }),
    }
}

fn sphere_sphere(a: &Sphere, b: &Sphere) -> NarrowResult {
    let delta = b.center - a.center;
    let distance = delta.length();
    let depth = a.radius + b.radius - distance;
    if depth <= 0.0 {
        return NarrowResult::Separated;
    }
    let normal = if distance > EPS {
        delta / distance
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    NarrowResult::Contact(Contact::new(
        depth,
        normal,
        a.center + normal * a.radius,
        b.center - normal * b.radius,
    ))
}

fn sphere_capsule(sphere: &Sphere, capsule: &Capsule) -> NarrowResult {
    let closest = closest_on_segment(sphere.center, capsule.a, capsule.b);
    let delta = closest - sphere.center;
    let distance = delta.length();
    let depth = sphere.radius + capsule.radius - distance;
    if depth <= 0.0 {
        return NarrowResult::Separated;
    }
    let normal = if distance > EPS {
        delta / distance
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    NarrowResult::Contact(Contact::new(
        depth,
        normal,
        sphere.center + normal * sphere.radius,
        closest - normal * capsule.radius,
    ))
}

fn capsule_capsule(a: &Capsule, b: &Capsule) -> NarrowResult {
    let (point_a, point_b) = closest_segment_segment(a.a, a.b, b.a, b.b);
    let delta = point_b - point_a;
    let distance = delta.length();
    let depth = a.radius + b.radius - distance;
    if depth <= 0.0 {
        return NarrowResult::Separated;
    }
    let normal = if distance > EPS {
        delta / distance
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    NarrowResult::Contact(Contact::new(
        depth,
        normal,
        point_a + normal * a.radius,
        point_b - normal * b.radius,
    ))
}

fn sphere_obb(sphere: &Sphere, obb: &Obb) -> NarrowResult {
    let local_center = obb_to_local(obb, sphere.center);
    let mut local_closest = [0.0; 3];
    for (axis, closest) in local_closest.iter_mut().enumerate() {
        *closest = local_center.component(axis).clamp(
            -obb.half_extents.component(axis),
            obb.half_extents.component(axis),
        );
    }
    let closest = Vec3::new(local_closest[0], local_closest[1], local_closest[2]);
    let delta = local_center - closest;
    let distance = delta.length();

    if distance > EPS {
        let depth = sphere.radius - distance;
        if depth <= 0.0 {
            return NarrowResult::Separated;
        }
        let local_normal = -delta / distance;
        let normal = obb_dir_to_world(obb, local_normal);
        return NarrowResult::Contact(Contact::new(
            depth,
            normal,
            sphere.center + normal * sphere.radius,
            obb_point_to_world(obb, closest),
        ));
    }

    let mut face_axis = 0;
    let mut face_distance = f64::INFINITY;
    for axis in 0..3 {
        let distance_to_face =
            obb.half_extents.component(axis) - local_center.component(axis).abs();
        if distance_to_face < face_distance {
            face_distance = distance_to_face;
            face_axis = axis;
        }
    }
    let sign = if local_center.component(face_axis) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let mut local_normal = Vec3::ZERO;
    local_normal.set_component(face_axis, sign);
    let mut local_face = local_center;
    local_face.set_component(face_axis, sign * obb.half_extents.component(face_axis));
    let normal = obb_dir_to_world(obb, local_normal);
    NarrowResult::Contact(Contact::new(
        sphere.radius + face_distance,
        normal,
        sphere.center + normal * sphere.radius,
        obb_point_to_world(obb, local_face),
    ))
}

fn capsule_obb(capsule: &Capsule, obb: &Obb) -> NarrowResult {
    let p0 = obb_to_local(obb, capsule.a);
    let p1 = obb_to_local(obb, capsule.b);

    if let Some((t_min, t_max)) = segment_aabb_interval(p0, p1, obb.half_extents) {
        let t = (t_min + t_max) * 0.5;
        let point = p0.lerp(p1, t);
        let mut face_axis = 0;
        let mut face_distance = f64::INFINITY;
        for axis in 0..3 {
            let distance_to_face = obb.half_extents.component(axis) - point.component(axis).abs();
            if distance_to_face < face_distance {
                face_distance = distance_to_face;
                face_axis = axis;
            }
        }
        let sign = if point.component(face_axis) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let mut local_normal = Vec3::ZERO;
        local_normal.set_component(face_axis, sign);
        let mut local_face = point;
        local_face.set_component(face_axis, sign * obb.half_extents.component(face_axis));
        let normal = obb_dir_to_world(obb, local_normal);
        return NarrowResult::Contact(Contact::new(
            capsule.radius + face_distance,
            normal,
            obb_point_to_world(obb, point) + normal * capsule.radius,
            obb_point_to_world(obb, local_face),
        ));
    }

    let local_aabb = Aabb {
        min: -obb.half_extents,
        max: obb.half_extents,
    };
    let (point, closest) = closest_segment_aabb(p0, p1, &local_aabb);
    let delta = closest - point;
    let distance = delta.length();
    let depth = capsule.radius - distance;
    if depth <= 0.0 {
        return NarrowResult::Separated;
    }
    let local_normal = if distance > EPS {
        delta / distance
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let normal = obb_dir_to_world(obb, local_normal);
    NarrowResult::Contact(Contact::new(
        depth,
        normal,
        obb_point_to_world(obb, point) + normal * capsule.radius,
        obb_point_to_world(obb, closest),
    ))
}

fn obb_obb(a: &Obb, b: &Obb) -> NarrowResult {
    let center_delta = b.center - a.center;
    let mut axes = Vec::with_capacity(15);
    axes.extend(a.axes);
    axes.extend(b.axes);
    for axis_a in &a.axes {
        for axis_b in &b.axes {
            let axis = axis_a.cross(*axis_b);
            if axis.length_sq() > EPS * EPS {
                axes.push(axis);
            }
        }
    }

    let mut best_depth = f64::INFINITY;
    let mut best_normal = Vec3::new(1.0, 0.0, 0.0);

    for axis in axes {
        let axis_length = axis.length();
        if axis_length <= EPS {
            continue;
        }
        let normal = axis / axis_length;
        let radius_a = projection_radius(a, normal);
        let radius_b = projection_radius(b, normal);
        let distance = center_delta.dot(normal).abs();
        let overlap = radius_a + radius_b - distance;
        if overlap <= 0.0 {
            return NarrowResult::Separated;
        }
        if overlap < best_depth {
            best_depth = overlap;
            best_normal = if center_delta.dot(normal) >= 0.0 {
                normal
            } else {
                -normal
            };
        }
    }

    if !best_depth.is_finite() {
        return NarrowResult::Unsupported("no valid OBB separating axis");
    }

    NarrowResult::Contact(Contact::new(
        best_depth,
        best_normal,
        obb_support(a, best_normal),
        obb_support(b, -best_normal),
    ))
}

fn sphere_triangle(sphere: &Sphere, triangle: &Triangle) -> NarrowResult {
    let closest = closest_point_on_triangle(sphere.center, triangle.a, triangle.b, triangle.c);
    let delta = closest - sphere.center;
    let distance = delta.length();
    if distance >= sphere.radius {
        return NarrowResult::Separated;
    }
    let normal = if distance > EPS {
        delta / distance
    } else {
        let edge1 = triangle.b - triangle.a;
        let edge2 = triangle.c - triangle.a;
        edge1.cross(edge2).normalize_or_zero()
    };
    NarrowResult::Contact(Contact::new(
        sphere.radius - distance,
        normal,
        sphere.center + normal * sphere.radius,
        closest,
    ))
}

fn aabb_to_obb(aabb: crate::math::Aabb) -> Obb {
    Obb {
        center: aabb.center(),
        axes: [
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
        ],
        half_extents: aabb.half_extents(),
    }
}

fn projection_radius(obb: &Obb, axis: Vec3) -> f64 {
    obb.half_extents.x * axis.dot(obb.axes[0]).abs()
        + obb.half_extents.y * axis.dot(obb.axes[1]).abs()
        + obb.half_extents.z * axis.dot(obb.axes[2]).abs()
}

fn obb_support(obb: &Obb, direction: Vec3) -> Vec3 {
    let mut point = obb.center;
    for (axis, extent) in obb.axes.iter().zip(obb.half_extents.components()) {
        let sign = if direction.dot(*axis) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        point += *axis * (extent * sign);
    }
    point
}

pub(crate) fn obb_to_local(obb: &Obb, point: Vec3) -> Vec3 {
    let delta = point - obb.center;
    Vec3::new(
        delta.dot(obb.axes[0]),
        delta.dot(obb.axes[1]),
        delta.dot(obb.axes[2]),
    )
}

pub(crate) fn obb_dir_to_world(obb: &Obb, local: Vec3) -> Vec3 {
    obb.axes[0] * local.x + obb.axes[1] * local.y + obb.axes[2] * local.z
}

fn obb_point_to_world(obb: &Obb, local: Vec3) -> Vec3 {
    obb.center + obb_dir_to_world(obb, local)
}

fn segment_aabb_interval(p0: Vec3, p1: Vec3, half_extents: Vec3) -> Option<(f64, f64)> {
    let direction = p1 - p0;
    if direction.length_sq() <= EPS * EPS {
        let inside = (0..3).all(|axis| p0.component(axis).abs() <= half_extents.component(axis));
        return if inside { Some((0.0, 0.0)) } else { None };
    }

    let mut t_min = 0.0_f64;
    let mut t_max = 1.0_f64;
    for axis in 0..3 {
        let d = direction.component(axis);
        if d.abs() <= EPS {
            if p0.component(axis).abs() > half_extents.component(axis) {
                return None;
            }
            continue;
        }
        let mut t1 = (-half_extents.component(axis) - p0.component(axis)) / d;
        let mut t2 = (half_extents.component(axis) - p0.component(axis)) / d;
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        t_min = t_min.max(t1);
        t_max = t_max.min(t2);
        if t_min > t_max {
            return None;
        }
    }
    Some((t_min, t_max))
}

pub(crate) fn closest_segment_aabb(p0: Vec3, p1: Vec3, aabb: &Aabb) -> (Vec3, Vec3) {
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

/// Ericson, Real-Time Collision Detection, 5.1.5.
pub fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }

    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return a + ab * v;
    }

    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return a + ac * w;
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b + (c - b) * w;
    }

    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    a + ab * v + ac * w
}

trait Components {
    fn components(self) -> [f64; 3];
}

impl Components for Vec3 {
    fn components(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sphere_sphere_overlap_and_separation() {
        let a = Shape::Sphere(Sphere {
            center: Vec3::ZERO,
            radius: 1.0,
        });
        let b = Shape::Sphere(Sphere {
            center: Vec3::new(1.5, 0.0, 0.0),
            radius: 1.0,
        });
        assert!(matches!(detect(&a, &b), NarrowResult::Contact(_)));

        let c = Shape::Sphere(Sphere {
            center: Vec3::new(3.0, 0.0, 0.0),
            radius: 1.0,
        });
        assert!(matches!(detect(&a, &c), NarrowResult::Separated));
    }

    #[test]
    fn obb_obb_overlap() {
        let a = Shape::Obb(Obb {
            center: Vec3::ZERO,
            axes: [
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
            ],
            half_extents: Vec3::splat(1.0),
        });
        let b = Shape::Obb(Obb {
            center: Vec3::new(1.5, 0.0, 0.0),
            axes: [
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
            ],
            half_extents: Vec3::splat(1.0),
        });
        assert!(matches!(detect(&a, &b), NarrowResult::Contact(_)));
    }

    #[test]
    fn sphere_triangle_closest_point() {
        let tri = Triangle {
            a: Vec3::new(0.0, 0.0, 0.0),
            b: Vec3::new(1.0, 0.0, 0.0),
            c: Vec3::new(0.0, 1.0, 0.0),
        };
        let sphere = Sphere {
            center: Vec3::new(0.25, 0.25, 1.0),
            radius: 1.5,
        };
        assert!(matches!(
            sphere_triangle(&sphere, &tri),
            NarrowResult::Contact(_)
        ));
    }
}
