//! Runtime trajectories.
//!
//! A trajectory is a bounded ring of transform samples per entity. It is both
//! an input to swept CCD and an output signal source: a scanner can answer
//! "did this entity pass through that wall between tick A and tick B?" without
//! relying only on endpoint overlap.
//!
//! Memory is explicitly bounded. Samples are canonical and ordered by tick.

use crate::math::{Aabb, Transform, Vec3};
use crate::shape::Shape;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrajectorySample {
    pub tick: u64,
    pub transform: Transform,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trajectory {
    pub entity: u64,
    pub samples: Vec<TrajectorySample>,
}

impl Trajectory {
    pub fn new(entity: u64) -> Self {
        Self {
            entity,
            samples: Vec::new(),
        }
    }

    pub fn from_samples(entity: u64, mut samples: Vec<TrajectorySample>) -> Self {
        samples.sort_by_key(|sample| sample.tick);
        Self { entity, samples }
    }

    pub fn push(&mut self, sample: TrajectorySample) {
        match self.samples.last_mut() {
            Some(last) if last.tick == sample.tick => {
                *last = sample;
                return;
            }
            Some(last) if last.tick > sample.tick => return,
            _ => {}
        }
        self.samples.push(sample);
    }

    pub fn start_tick(&self) -> Option<u64> {
        self.samples.first().map(|sample| sample.tick)
    }

    pub fn end_tick(&self) -> Option<u64> {
        self.samples.last().map(|sample| sample.tick)
    }

    pub fn sample_at(&self, tick: f64) -> Option<Transform> {
        if self.samples.is_empty() {
            return None;
        }
        if tick <= self.samples[0].tick as f64 {
            return Some(self.samples[0].transform);
        }
        let last = self.samples.last()?;
        if tick >= last.tick as f64 {
            return Some(last.transform);
        }
        let index = self
            .samples
            .partition_point(|sample| (sample.tick as f64) <= tick);
        if index == 0 {
            return Some(self.samples[0].transform);
        }
        let a = &self.samples[index - 1];
        let b = &self.samples[index];
        let span = (b.tick - a.tick) as f64;
        if span <= 0.0 {
            return Some(b.transform);
        }
        let t = ((tick - a.tick as f64) / span).clamp(0.0, 1.0);
        Some(lerp_transform(a.transform, b.transform, t))
    }

    pub fn segment(&self, tick0: f64, tick1: f64) -> Option<(Transform, Transform)> {
        Some((self.sample_at(tick0)?, self.sample_at(tick1)?))
    }

    pub fn velocity(&self, tick0: f64, tick1: f64, tick_hz: f64) -> Option<Vec3> {
        let (a, b) = self.segment(tick0, tick1)?;
        let dt = (tick1 - tick0).abs() / tick_hz.max(1.0e-9);
        if dt <= 1.0e-9 {
            return Some(Vec3::ZERO);
        }
        Some((b.translation - a.translation) / dt)
    }

    pub fn swept_aabb(&self, local_shape: &Shape) -> Option<Aabb> {
        self.samples
            .iter()
            .filter_map(|sample| local_shape.transformed(&sample.transform).ok())
            .map(|shape| shape.aabb())
            .reduce(|a, b| a.union(&b))
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TrajectoryBuffer {
    pub capacity_per_entity: usize,
    pub trajectories: BTreeMap<u64, VecDeque<TrajectorySample>>,
}

impl TrajectoryBuffer {
    pub fn new(capacity_per_entity: usize) -> Self {
        Self {
            capacity_per_entity: capacity_per_entity.max(2),
            trajectories: BTreeMap::new(),
        }
    }

    pub fn push(&mut self, sample: TrajectorySample, entity: u64) {
        let queue = self.trajectories.entry(entity).or_default();
        if queue.len() >= self.capacity_per_entity {
            queue.pop_front();
        }
        queue.push_back(sample);
    }

    pub fn snapshot(&self) -> Vec<Trajectory> {
        self.trajectories
            .iter()
            .map(|(&entity, queue)| {
                Trajectory::from_samples(entity, queue.iter().cloned().collect())
            })
            .collect()
    }

    pub fn get(&self, entity: u64) -> Option<Trajectory> {
        self.trajectories
            .get(&entity)
            .map(|queue| Trajectory::from_samples(entity, queue.iter().cloned().collect()))
    }
}

fn lerp_transform(a: Transform, b: Transform, t: f64) -> Transform {
    let translation = a.translation.lerp(b.translation, t);
    let scale = a.scale.lerp(b.scale, t);
    let rotation = lerp_normalized_quat(a.rotation, b.rotation, t);
    Transform::new(translation, rotation, scale)
}

fn lerp_normalized_quat(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    // Shortest-arc lerp is enough for scanner samples; slerp can replace it
    // without changing the trajectory contract.
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let sign = if dot < 0.0 { -1.0 } else { 1.0 };
    let mut q = [
        a[0] + (b[0] * sign - a[0]) * t,
        a[1] + (b[1] * sign - a[1]) * t,
        a[2] + (b[2] * sign - a[2]) * t,
        a[3] + (b[3] * sign - a[3]) * t,
    ];
    let norm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if norm > 0.0 {
        for value in &mut q {
            *value /= norm;
        }
    } else {
        q = [0.0, 0.0, 0.0, 1.0];
    }
    q
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolates_between_samples() {
        let trajectory = Trajectory::from_samples(
            1,
            vec![
                TrajectorySample {
                    tick: 0,
                    transform: Transform::new(Vec3::ZERO, [0.0, 0.0, 0.0, 1.0], Vec3::splat(1.0)),
                },
                TrajectorySample {
                    tick: 10,
                    transform: Transform::new(
                        Vec3::new(10.0, 0.0, 0.0),
                        [0.0, 0.0, 0.0, 1.0],
                        Vec3::splat(1.0),
                    ),
                },
            ],
        );
        let mid = trajectory.sample_at(5.0).unwrap();
        assert!((mid.translation.x - 5.0).abs() < 1.0e-12);
    }

    #[test]
    fn buffer_is_bounded() {
        let mut buffer = TrajectoryBuffer::new(3);
        for tick in 0..10 {
            buffer.push(
                TrajectorySample {
                    tick,
                    transform: Transform::identity(),
                },
                7,
            );
        }
        let trajectory = buffer.get(7).unwrap();
        assert_eq!(trajectory.samples.len(), 3);
        assert_eq!(trajectory.start_tick(), Some(7));
    }
}
