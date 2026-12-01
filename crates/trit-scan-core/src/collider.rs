//! Collider instance: local shape + world transform + layer/mask.

use crate::math::{Transform, Vec3};
use crate::shape::{Shape, ShapeError};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Collider {
    pub entity: u64,
    pub shape: Shape,
    pub transform: Transform,
    pub local_offset: Vec3,
    pub layer: u32,
    pub mask: u32,
    pub is_trigger: bool,
    pub enabled: bool,
}

impl Collider {
    pub fn new(entity: u64, shape: Shape) -> Self {
        Self {
            entity,
            shape,
            transform: Transform::identity(),
            local_offset: Vec3::ZERO,
            layer: 0,
            mask: u32::MAX,
            is_trigger: false,
            enabled: true,
        }
    }

    pub fn with_transform(mut self, transform: Transform) -> Self {
        self.transform = transform;
        self
    }

    pub fn with_local_offset(mut self, offset: Vec3) -> Self {
        self.local_offset = offset;
        self
    }

    pub fn with_layer_mask(mut self, layer: u32, mask: u32) -> Self {
        self.layer = layer;
        self.mask = mask;
        self
    }

    pub fn with_trigger(mut self, is_trigger: bool) -> Self {
        self.is_trigger = is_trigger;
        self
    }

    pub fn world_shape(&self) -> Result<Shape, ShapeError> {
        if !self.enabled {
            return Err(ShapeError::InvalidShape);
        }
        if self.layer >= 32 {
            return Err(ShapeError::InvalidShape);
        }
        let shape = self.shape.transformed(&self.transform)?;
        let offset = self.transform.apply_dir(self.local_offset);
        Ok(shape.translated(offset))
    }

    pub fn interacts(&self, other: &Collider) -> bool {
        if !self.enabled || !other.enabled {
            return false;
        }
        if self.is_trigger || other.is_trigger {
            return false;
        }
        if self.layer >= 32 || other.layer >= 32 {
            return false;
        }
        let a_hits_b = self.mask & (1u32 << other.layer) != 0;
        let b_hits_a = other.mask & (1u32 << self.layer) != 0;
        a_hits_b && b_hits_a
    }
}
