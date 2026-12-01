//! Collider shapes and world-space resolution.

use crate::math::{Aabb, EPS, Transform, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sphere {
    pub center: Vec3,
    pub radius: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Capsule {
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Obb {
    pub center: Vec3,
    pub axes: [Vec3; 3],
    pub half_extents: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Triangle {
    pub a: Vec3,
    pub b: Vec3,
    pub c: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    Sphere(Sphere),
    Capsule(Capsule),
    Obb(Obb),
    Aabb(Aabb),
    Triangle(Triangle),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeError {
    NonFinite,
    ZeroScale,
    NonUniformScale,
    InvalidShape,
}

impl ShapeError {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NonFinite => "shape contains non-finite values",
            Self::ZeroScale => "transform scale is zero or too small",
            Self::NonUniformScale => "non-uniform scale is unsupported for this shape",
            Self::InvalidShape => "shape is invalid (radius/extent must be positive)",
        }
    }
}

impl Shape {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Sphere(_) => "sphere",
            Self::Capsule(_) => "capsule",
            Self::Obb(_) => "box",
            Self::Aabb(_) => "aabb",
            Self::Triangle(_) => "triangle",
        }
    }

    pub fn is_valid(&self) -> bool {
        match self {
            Self::Sphere(s) => s.center.is_finite() && s.radius.is_finite() && s.radius > EPS,
            Self::Capsule(c) => {
                c.a.is_finite() && c.b.is_finite() && c.radius.is_finite() && c.radius > EPS
            }
            Self::Obb(o) => {
                o.center.is_finite()
                    && o.half_extents.is_finite()
                    && o.half_extents.x > EPS
                    && o.half_extents.y > EPS
                    && o.half_extents.z > EPS
                    && o.axes
                        .iter()
                        .all(|axis| axis.is_finite() && axis.length_sq() > EPS)
            }
            Self::Aabb(a) => a.is_valid(),
            Self::Triangle(t) => t.a.is_finite() && t.b.is_finite() && t.c.is_finite(),
        }
    }

    pub fn aabb(&self) -> Aabb {
        match self {
            Self::Sphere(s) => Aabb::from_sphere(s.center, s.radius),
            Self::Capsule(c) => {
                let seg = Aabb::from_points([c.a, c.b]).unwrap_or(Aabb::new(c.a, c.a));
                seg.expand(c.radius)
            }
            Self::Obb(o) => {
                let extent = o.axes[0].abs() * o.half_extents.x
                    + o.axes[1].abs() * o.half_extents.y
                    + o.axes[2].abs() * o.half_extents.z;
                Aabb::from_center_half(o.center, extent)
            }
            Self::Aabb(a) => *a,
            Self::Triangle(t) => Aabb::from_points([t.a, t.b, t.c]).unwrap_or(Aabb::new(t.a, t.a)),
        }
    }

    pub fn translated(&self, delta: Vec3) -> Self {
        match self {
            Self::Sphere(s) => Self::Sphere(Sphere {
                center: s.center + delta,
                radius: s.radius,
            }),
            Self::Capsule(c) => Self::Capsule(Capsule {
                a: c.a + delta,
                b: c.b + delta,
                radius: c.radius,
            }),
            Self::Obb(o) => Self::Obb(Obb {
                center: o.center + delta,
                axes: o.axes,
                half_extents: o.half_extents,
            }),
            Self::Aabb(a) => Self::Aabb(Aabb {
                min: a.min + delta,
                max: a.max + delta,
            }),
            Self::Triangle(t) => Self::Triangle(Triangle {
                a: t.a + delta,
                b: t.b + delta,
                c: t.c + delta,
            }),
        }
    }

    /// Transform a local shape to world space.
    ///
    /// Sphere/capsule require uniform scale; box supports non-uniform scale.
    /// Triangle vertices are transformed directly. AABB is conservatively re-fit
    /// from its 8 transformed corners.
    pub fn transformed(&self, transform: &Transform) -> Result<Self, ShapeError> {
        let transform = transform.normalized().map_err(|_| ShapeError::NonFinite)?;
        let scale = transform.scale.abs();
        if scale.x <= EPS || scale.y <= EPS || scale.z <= EPS {
            return Err(ShapeError::ZeroScale);
        }

        match self {
            Self::Sphere(s) => {
                let uniform = transform
                    .uniform_scale()
                    .ok_or(ShapeError::NonUniformScale)?;
                let center = transform.apply_point(s.center);
                if !center.is_finite() || !uniform.is_finite() || uniform <= EPS {
                    return Err(ShapeError::NonFinite);
                }
                Ok(Self::Sphere(Sphere {
                    center,
                    radius: s.radius * uniform,
                }))
            }
            Self::Capsule(c) => {
                let uniform = transform
                    .uniform_scale()
                    .ok_or(ShapeError::NonUniformScale)?;
                let a = transform.apply_point(c.a);
                let b = transform.apply_point(c.b);
                if !a.is_finite() || !b.is_finite() || uniform <= EPS {
                    return Err(ShapeError::NonFinite);
                }
                Ok(Self::Capsule(Capsule {
                    a,
                    b,
                    radius: c.radius * uniform,
                }))
            }
            Self::Obb(o) => {
                let center = transform.apply_point(o.center);
                let mut axes = [Vec3::ZERO; 3];
                let mut half = o.half_extents;
                for (i, source_axis) in o.axes.iter().enumerate() {
                    let axis = transform.apply_dir(*source_axis);
                    let len = axis.length();
                    if !axis.is_finite() || len <= EPS {
                        return Err(ShapeError::InvalidShape);
                    }
                    axes[i] = axis / len;
                    half.set_component(i, half.component(i) * len);
                }
                if !center.is_finite()
                    || !half.is_finite()
                    || half.x <= EPS
                    || half.y <= EPS
                    || half.z <= EPS
                {
                    return Err(ShapeError::InvalidShape);
                }
                Ok(Self::Obb(Obb {
                    center,
                    axes,
                    half_extents: half,
                }))
            }
            Self::Aabb(a) => {
                let corners = [
                    Vec3::new(a.min.x, a.min.y, a.min.z),
                    Vec3::new(a.min.x, a.min.y, a.max.z),
                    Vec3::new(a.min.x, a.max.y, a.min.z),
                    Vec3::new(a.min.x, a.max.y, a.max.z),
                    Vec3::new(a.max.x, a.min.y, a.min.z),
                    Vec3::new(a.max.x, a.min.y, a.max.z),
                    Vec3::new(a.max.x, a.max.y, a.min.z),
                    Vec3::new(a.max.x, a.max.y, a.max.z),
                ];
                let world = corners.map(|p| transform.apply_point(p));
                let aabb = Aabb::from_points(world).ok_or(ShapeError::NonFinite)?;
                if !aabb.is_valid() {
                    return Err(ShapeError::InvalidShape);
                }
                Ok(Self::Aabb(aabb))
            }
            Self::Triangle(t) => {
                let a = transform.apply_point(t.a);
                let b = transform.apply_point(t.b);
                let c = transform.apply_point(t.c);
                if !a.is_finite() || !b.is_finite() || !c.is_finite() {
                    return Err(ShapeError::NonFinite);
                }
                Ok(Self::Triangle(Triangle { a, b, c }))
            }
        }
    }
}
