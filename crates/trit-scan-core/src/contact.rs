//! Contact data shared by narrowphase and sweep.

use crate::math::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub depth: f64,
    pub normal: Vec3,
    pub point_a: Vec3,
    pub point_b: Vec3,
    pub toi: Option<f64>,
}

impl Contact {
    pub fn new(depth: f64, normal: Vec3, point_a: Vec3, point_b: Vec3) -> Self {
        Self {
            depth,
            normal,
            point_a,
            point_b,
            toi: None,
        }
    }

    pub fn with_toi(mut self, toi: f64) -> Self {
        self.toi = Some(toi);
        self
    }
}
