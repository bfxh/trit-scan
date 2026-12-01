//! Structured signals emitted by scans and sweeps.
//!
//! Signals are the agent-facing event stream. They are ordered deterministically
//! by `(tick, kind_rank, entity_a, entity_b, id)`. The bus is bounded; persistent
//! contacts are dropped before failures/unknowns/tunnels.

use crate::contact::Contact;
use crate::verdict::Verdict;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum Severity {
    Low = 0,
    Medium = 1,
    High = 2,
    Critical = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignalKind {
    ContactBegin,
    ContactPersist,
    ContactEnd,
    Tunnel,
    Unknown,
    BroadphaseStats,
    ScanFinding,
    TrajectorySample,
}

impl SignalKind {
    pub fn rank(self) -> u8 {
        match self {
            Self::Unknown => 0,
            Self::Tunnel => 1,
            Self::ScanFinding => 2,
            Self::ContactBegin => 3,
            Self::ContactPersist => 4,
            Self::ContactEnd => 5,
            Self::BroadphaseStats => 6,
            Self::TrajectorySample => 7,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Signal {
    pub id: u64,
    pub tick: u64,
    pub kind: SignalKind,
    pub severity: Severity,
    pub verdict: Verdict,
    pub entities: [u64; 2],
    pub depth: f64,
    pub normal: Option<crate::math::Vec3>,
    pub point_a: Option<crate::math::Vec3>,
    pub point_b: Option<crate::math::Vec3>,
    pub toi: Option<f64>,
    pub evidence: String,
}

impl Signal {
    pub fn contact(
        id: u64,
        tick: u64,
        kind: SignalKind,
        severity: Severity,
        a: u64,
        b: u64,
        contact: &Contact,
    ) -> Self {
        let mut evidence = format!(
            "depth={:.6}; normal=({:.4},{:.4},{:.4})",
            contact.depth, contact.normal.x, contact.normal.y, contact.normal.z
        );
        if let Some(toi) = contact.toi {
            evidence.push_str(&format!("; toi={toi:.6}"));
        }
        Self {
            id,
            tick,
            kind,
            severity,
            verdict: Verdict::Fail,
            entities: [a, b],
            depth: contact.depth,
            normal: Some(contact.normal),
            point_a: Some(contact.point_a),
            point_b: Some(contact.point_b),
            toi: contact.toi,
            evidence,
        }
    }

    pub fn unknown(id: u64, tick: u64, a: u64, b: u64, reason: impl Into<String>) -> Self {
        Self {
            id,
            tick,
            kind: SignalKind::Unknown,
            severity: Severity::Medium,
            verdict: Verdict::Unknown,
            entities: [a, b],
            depth: 0.0,
            normal: None,
            point_a: None,
            point_b: None,
            toi: None,
            evidence: reason.into(),
        }
    }

    pub fn ordering_key(&self) -> (u64, u8, u64, u64, u64) {
        (
            self.tick,
            self.kind.rank(),
            self.entities[0],
            self.entities[1],
            self.id,
        )
    }
}

#[derive(Clone, Debug, Default)]
pub struct SignalBus {
    pub capacity: usize,
    pub next_id: u64,
    queue: VecDeque<Signal>,
}

impl SignalBus {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(16),
            next_id: 1,
            queue: VecDeque::new(),
        }
    }

    pub fn emit(&mut self, mut signal: Signal) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        signal.id = id;
        if self.queue.len() >= self.capacity {
            self.drop_policy();
        }
        self.queue.push_back(signal);
        id
    }

    fn drop_policy(&mut self) {
        // Drop the oldest persistent/contact event first. Never drop the newest
        // unknown, tunnel, or failure if an alternative exists.
        if let Some(index) = self.queue.iter().position(|signal| {
            matches!(
                signal.kind,
                SignalKind::ContactPersist
                    | SignalKind::ContactEnd
                    | SignalKind::TrajectorySample
                    | SignalKind::BroadphaseStats
            )
        }) {
            self.queue.remove(index);
        } else {
            self.queue.pop_front();
        }
    }

    pub fn drain(&mut self) -> Vec<Signal> {
        self.queue.drain(..).collect()
    }

    pub fn snapshot(&self) -> Vec<Signal> {
        self.queue.iter().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}
