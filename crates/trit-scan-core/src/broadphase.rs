//! BVH broadphase.
//!
//! Build is top-down median split on the longest centroid axis. Leaves hold up
//! to 4 AABBs. Queries are iterative (no recursion on the hot path). The tree is
//! rebuilt per scan in v0.1; incremental refit is a later optimization.

use crate::math::Aabb;
use serde::{Deserialize, Serialize};

const LEAF_SIZE: usize = 4;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Node {
    aabb: Aabb,
    left: u32,
    right: u32,
    start: u32,
    count: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Bvh {
    nodes: Vec<Node>,
    order: Vec<usize>,
    aabbs: Vec<Aabb>,
}

impl Bvh {
    pub fn build(aabbs: &[Aabb]) -> Self {
        let mut bvh = Self {
            nodes: Vec::new(),
            order: Vec::with_capacity(aabbs.len()),
            aabbs: aabbs.to_vec(),
        };
        if aabbs.is_empty() {
            return bvh;
        }
        let mut items: Vec<usize> = (0..aabbs.len()).collect();
        bvh.build_node(&mut items);
        bvh
    }

    fn build_node(&mut self, items: &mut [usize]) -> u32 {
        let node_index = self.nodes.len() as u32;
        let aabb = items
            .iter()
            .map(|&i| self.aabbs[i])
            .reduce(|a, b| a.union(&b))
            .expect("non-empty items");
        self.nodes.push(Node {
            aabb,
            left: u32::MAX,
            right: u32::MAX,
            start: 0,
            count: 0,
        });

        if items.len() <= LEAF_SIZE {
            let start = self.order.len() as u32;
            self.order.extend_from_slice(items);
            self.nodes[node_index as usize].start = start;
            self.nodes[node_index as usize].count = items.len() as u32;
            return node_index;
        }

        let mut min = self.aabbs[items[0]].center();
        let mut max = min;
        for &i in items.iter() {
            let center = self.aabbs[i].center();
            min = min.min(center);
            max = max.max(center);
        }
        let extent = max - min;
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.y >= extent.z {
            1
        } else {
            2
        };

        items.sort_unstable_by(|&a, &b| {
            self.aabbs[a]
                .center()
                .component(axis)
                .total_cmp(&self.aabbs[b].center().component(axis))
                .then_with(|| a.cmp(&b))
        });

        let mid = items.len() / 2;
        let (left_items, right_items) = items.split_at_mut(mid);
        let left = self.build_node(left_items);
        let right = self.build_node(right_items);
        self.nodes[node_index as usize].left = left;
        self.nodes[node_index as usize].right = right;
        node_index
    }

    pub fn is_empty(&self) -> bool {
        self.aabbs.is_empty()
    }

    pub fn len(&self) -> usize {
        self.aabbs.len()
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn leaf_count(&self) -> usize {
        self.nodes.iter().filter(|node| node.count > 0).count()
    }

    pub fn query_aabb(&self, query: &Aabb, out: &mut Vec<usize>) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0u32);
        while let Some(node_index) = stack.pop() {
            let node = &self.nodes[node_index as usize];
            if !node.aabb.overlaps(query) {
                continue;
            }
            if node.count > 0 {
                let start = node.start as usize;
                let end = start + node.count as usize;
                for &i in &self.order[start..end] {
                    if self.aabbs[i].overlaps(query) {
                        out.push(i);
                    }
                }
            } else {
                if node.left != u32::MAX {
                    stack.push(node.left);
                }
                if node.right != u32::MAX {
                    stack.push(node.right);
                }
            }
        }
    }

    /// Candidate pairs, `(i, j)` with `i < j`, sorted for determinism.
    pub fn query_pairs(&self) -> Vec<(usize, usize)> {
        let mut pairs = Vec::new();
        let mut hits = Vec::new();
        for i in 0..self.aabbs.len() {
            hits.clear();
            self.query_aabb(&self.aabbs[i], &mut hits);
            for &j in &hits {
                if j > i {
                    pairs.push((i, j));
                }
            }
        }
        pairs.sort_unstable();
        pairs.dedup();
        pairs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Vec3;

    #[test]
    fn bvh_finds_overlapping_pairs() {
        let aabbs = vec![
            Aabb::new(Vec3::ZERO, Vec3::splat(1.0)),
            Aabb::new(Vec3::splat(0.5), Vec3::splat(1.5)),
            Aabb::new(Vec3::splat(3.0), Vec3::splat(4.0)),
        ];
        let bvh = Bvh::build(&aabbs);
        let pairs = bvh.query_pairs();
        assert_eq!(pairs, vec![(0, 1)]);
    }

    #[test]
    fn bvh_handles_recursive_splits() {
        let aabbs: Vec<_> = (0..100)
            .map(|i| {
                let x = i as f64 * 3.0;
                Aabb::new(Vec3::new(x - 0.5, -0.5, -0.5), Vec3::new(x + 0.5, 0.5, 0.5))
            })
            .collect();
        let bvh = Bvh::build(&aabbs);
        assert_eq!(bvh.len(), 100);
        assert!(bvh.query_pairs().is_empty());
        assert!(bvh.node_count() > 1);
    }

    #[test]
    fn bvh_reports_all_overlapping_pairs() {
        let aabbs: Vec<_> = (0..20)
            .map(|_| Aabb::new(Vec3::splat(-1.0), Vec3::splat(1.0)))
            .collect();
        let bvh = Bvh::build(&aabbs);
        assert_eq!(bvh.query_pairs().len(), 20 * 19 / 2);
    }

    #[test]
    fn bvh_empty_is_safe() {
        let bvh = Bvh::build(&[]);
        assert!(bvh.is_empty());
        assert!(bvh.query_pairs().is_empty());
    }
}
