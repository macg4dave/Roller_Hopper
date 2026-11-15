//! Nested projections of the same infrastructure. View keys never become entity identities.

mod layout;
mod projection;
#[cfg(test)]
mod tests;

pub(crate) use layout::{Camera, WorkspaceLayout};

use serde::{Deserialize, Serialize};

use super::{CardId, Connection, DeviceId, GroupId, Point};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub(crate) enum Scope {
    #[default]
    Overview,
    Bubble(GroupId),
    Machine(DeviceId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) enum NodeKey {
    Machine(DeviceId),
    Interface(CardId),
    Exterior(CardId),
}

/// A panel's sockets retain the actual card IDs even when their owner is collapsed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WorkspaceNode {
    pub(crate) key: NodeKey,
    pub(crate) device: DeviceId,
    pub(crate) cards: Vec<CardId>,
    pub(crate) position: Point,
}

impl WorkspaceNode {
    pub(crate) const WIDTH: f32 = 260.0;
    pub(crate) const HEADER: f32 = 76.0;
    pub(crate) const PORT: f32 = 30.0;

    pub(crate) fn height(&self) -> f32 {
        Self::HEADER + count(self.cards.len()) * Self::PORT + 12.0
    }

    pub(crate) fn corners(&self) -> [Point; 2] {
        [
            self.position,
            Point {
                x: self.position.x + Self::WIDTH,
                y: self.position.y + self.height(),
            },
        ]
    }

    pub(crate) fn socket(&self, card: CardId, right: bool) -> Option<Point> {
        let index = self.cards.iter().position(|id| *id == card)?;
        Some(Point {
            x: self.position.x + if right { Self::WIDTH } else { 0.0 },
            y: self.position.y + Self::HEADER + (count(index) + 0.5) * Self::PORT,
        })
    }
}

fn count(value: usize) -> f32 {
    f32::from(u16::try_from(value).unwrap_or(u16::MAX))
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WorkspaceEdge {
    pub(crate) connection: Connection,
    pub(crate) from: Point,
    pub(crate) to: Point,
    pub(crate) boundary: Option<(CardId, Point)>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct WorkspaceScene {
    pub(crate) nodes: Vec<WorkspaceNode>,
    pub(crate) edges: Vec<WorkspaceEdge>,
}
