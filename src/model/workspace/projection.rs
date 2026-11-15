//! Collapses containment, not connectivity: every visible wire still names its real endpoints.

use std::collections::HashMap;

use super::{NodeKey, Scope, WorkspaceEdge, WorkspaceNode, WorkspaceScene, count};
use crate::model::{Arrangement, CardId, DeviceId, Network, Point};

impl Network {
    pub(crate) fn workspace_can_wire(
        &self,
        from: CardId,
        to: CardId,
        relationship: crate::model::RelationshipKind,
    ) -> bool {
        use crate::model::{InterfaceKind, RelationshipKind};
        let (Some(a), Some(b)) = (self.card(from), self.card(to)) else {
            return false;
        };
        self.can_join(from, to, relationship)
            && match relationship {
                RelationshipKind::Physical => {
                    [a.interface_kind, b.interface_kind].iter().all(|kind| {
                        matches!(kind, InterfaceKind::Physical | InterfaceKind::SwitchPort)
                    })
                }
                RelationshipKind::VirtualPeer => {
                    [a.interface_kind, b.interface_kind].contains(&InterfaceKind::Virtual)
                }
                RelationshipKind::BridgeMember => {
                    [a.interface_kind, b.interface_kind].contains(&InterfaceKind::Bridge)
                }
                RelationshipKind::Routed => true,
            }
    }
    /// The nearest visible ancestor of a machine; bounded even for unchecked input.
    fn workspace_owner(&self, device: DeviceId, scope: Scope) -> Option<DeviceId> {
        let mut at = self.device(device)?;
        for _ in 0..=self.devices().len() {
            if scope == Scope::Machine(at.id) {
                return None;
            }
            if at.host.is_none() || at.host.map(Scope::Machine) == Some(scope) {
                return Some(at.id);
            }
            at = self.device(at.host?)?;
        }
        None
    }

    fn workspace_endpoint(&self, card: CardId, scope: Scope, arrangement: &Arrangement) -> NodeKey {
        let owner = self.card_owner(card).map(|d| d.id);
        if owner.map(Scope::Machine) == Some(scope) {
            return NodeKey::Interface(card);
        }
        if let Scope::Bubble(group) = scope {
            let members = arrangement
                .bubbles()
                .iter()
                .find(|bubble| bubble.group == group);
            let mut at = owner;
            for _ in 0..=self.devices().len() {
                let Some(device) = at.and_then(|id| self.device(id)) else {
                    break;
                };
                if members.is_some_and(|bubble| bubble.members.contains(&device.id)) {
                    return NodeKey::Machine(device.id);
                }
                at = device.host;
            }
            return NodeKey::Exterior(card);
        }
        let visible = owner.and_then(|id| self.workspace_owner(id, scope));
        let included = visible.filter(|id| match scope {
            Scope::Overview => true,
            Scope::Machine(host) => self.device(*id).is_some_and(|d| d.host == Some(host)),
            Scope::Bubble(group) => arrangement
                .bubbles()
                .iter()
                .any(|b| b.group == group && b.members.contains(id)),
        });
        included.map_or(NodeKey::Exterior(card), NodeKey::Machine)
    }

    pub(crate) fn workspace_scene(
        &self,
        scope: Scope,
        arrangement: &Arrangement,
    ) -> WorkspaceScene {
        let mut nodes = self.workspace_nodes(scope, arrangement);
        let connections = self.map_connections();
        for link in &connections {
            let from = self.workspace_endpoint(link.upstream, scope, arrangement);
            let to = self.workspace_endpoint(link.downstream, scope, arrangement);
            if from == to
                || (matches!(from, NodeKey::Exterior(_)) && matches!(to, NodeKey::Exterior(_)))
            {
                continue;
            }
            for (key, card) in [(from, link.upstream), (to, link.downstream)] {
                if let Some(node) = nodes.iter_mut().find(|node| node.key == key) {
                    if !node.cards.contains(&card) {
                        node.cards.push(card);
                    }
                } else if let Some(owner) = self.card_owner(card) {
                    nodes.push(WorkspaceNode {
                        key,
                        device: owner.id,
                        cards: vec![card],
                        position: Point::default(),
                    });
                }
            }
        }
        place_nodes(&mut nodes, scope, arrangement);
        let edges = project_edges(&nodes, &connections);
        WorkspaceScene { nodes, edges }
    }

    fn workspace_nodes(&self, scope: Scope, arrangement: &Arrangement) -> Vec<WorkspaceNode> {
        let mut nodes = Vec::new();
        for device in self.devices() {
            let included = match scope {
                Scope::Overview => device.host.is_none(),
                Scope::Machine(host) => device.host == Some(host),
                Scope::Bubble(group) => arrangement
                    .bubbles()
                    .iter()
                    .any(|b| b.group == group && b.members.contains(&device.id)),
            };
            if included {
                nodes.push(WorkspaceNode {
                    key: NodeKey::Machine(device.id),
                    device: device.id,
                    cards: device.cards.iter().map(|c| c.id).collect(),
                    position: Point::default(),
                });
            }
            if scope == Scope::Machine(device.id) {
                nodes.extend(device.cards.iter().map(|card| WorkspaceNode {
                    key: NodeKey::Interface(card.id),
                    device: device.id,
                    cards: vec![card.id],
                    position: Point::default(),
                }));
            }
        }
        nodes
    }
}

fn place_nodes(nodes: &mut [WorkspaceNode], scope: Scope, arrangement: &Arrangement) {
    let mut y = [120.0_f32; 6];
    let outside_x = if scope == Scope::Overview {
        arrangement
            .bubbles()
            .iter()
            .map(|bubble| bubble.origin.x + bubble.size.x + 120.0)
            .fold(60.0_f32, f32::max)
    } else {
        60.0
    };
    for (index, node) in nodes.iter_mut().enumerate() {
        let column = match node.key {
            NodeKey::Machine(_) => {
                if scope == Scope::Overview {
                    index % 3
                } else {
                    0
                }
            }
            NodeKey::Interface(_) => 1 + index % 2,
            NodeKey::Exterior(_) => 3,
        };
        let fallback = Point {
            x: count(column) * 380.0 + outside_x,
            y: y.get(column).copied().unwrap_or(120.0),
        };
        if let Some(next) = y.get_mut(column) {
            *next += node.height() + 80.0;
        }
        let fallback = if scope == Scope::Overview {
            overview_position(node, arrangement, fallback)
        } else {
            fallback
        };
        node.position = arrangement
            .workspace
            .position(scope, node.key)
            .unwrap_or(fallback);
    }
}

fn node_sockets(nodes: &[WorkspaceNode]) -> HashMap<CardId, (NodeKey, Point, Point)> {
    nodes
        .iter()
        .flat_map(|node| {
            node.cards.iter().filter_map(|&card| {
                Some((
                    card,
                    (
                        node.key,
                        node.socket(card, true)?,
                        node.socket(card, false)?,
                    ),
                ))
            })
        })
        .collect()
}

fn project_edges(
    nodes: &[WorkspaceNode],
    connections: &[crate::model::Connection],
) -> Vec<WorkspaceEdge> {
    let sockets = node_sockets(nodes);
    let interior = nodes
        .iter()
        .filter(|node| !matches!(node.key, NodeKey::Exterior(_)));
    let left = interior
        .clone()
        .map(|node| node.position.x - 80.0)
        .reduce(f32::min)
        .unwrap_or_default();
    let right = interior
        .map(|node| node.position.x + WorkspaceNode::WIDTH + 80.0)
        .reduce(f32::max)
        .unwrap_or_default();
    connections
        .iter()
        .copied()
        .filter_map(|connection| {
            let &(from_key, from_right, from_left) = sockets.get(&connection.upstream)?;
            let &(to_key, to_right, to_left) = sockets.get(&connection.downstream)?;
            let (from, to) = match from_right.x.total_cmp(&to_right.x) {
                std::cmp::Ordering::Less => (from_right, to_left),
                std::cmp::Ordering::Equal => (from_right, to_right),
                std::cmp::Ordering::Greater => (from_left, to_right),
            };
            (from_key != to_key
                && !(matches!(from_key, NodeKey::Exterior(_))
                    && matches!(to_key, NodeKey::Exterior(_))))
            .then_some(WorkspaceEdge {
                connection,
                from,
                to,
                boundary: boundary_socket(
                    connection,
                    [(from_key, from), (to_key, to)],
                    [left, right],
                ),
            })
        })
        .collect()
}

fn boundary_socket(
    connection: crate::model::Connection,
    [(from_key, from), (to_key, to)]: [(NodeKey, Point); 2],
    [left, right]: [f32; 2],
) -> Option<(CardId, Point)> {
    let (card, inside, outside) = match (from_key, to_key) {
        (NodeKey::Exterior(_), NodeKey::Machine(_) | NodeKey::Interface(_)) => {
            (connection.downstream, to, from)
        }
        (NodeKey::Machine(_) | NodeKey::Interface(_), NodeKey::Exterior(_)) => {
            (connection.upstream, from, to)
        }
        (
            NodeKey::Machine(_) | NodeKey::Interface(_),
            NodeKey::Machine(_) | NodeKey::Interface(_),
        )
        | (NodeKey::Exterior(_), NodeKey::Exterior(_)) => return None,
    };
    Some((
        card,
        Point {
            x: if outside.x < left { left } else { right },
            y: inside.y,
        },
    ))
}

fn overview_position(node: &WorkspaceNode, arrangement: &Arrangement, fallback: Point) -> Point {
    arrangement
        .bubbles()
        .iter()
        .find(|bubble| bubble.members.contains(&node.device))
        .map_or_else(
            || {
                node.cards
                    .first()
                    .and_then(|card| arrangement.saved_position(*card))
                    .unwrap_or(fallback)
            },
            |bubble| {
                let slot = bubble
                    .members
                    .iter()
                    .position(|id| *id == node.device)
                    .unwrap_or_default();
                Point {
                    x: bubble.origin.x + 60.0 + count(slot % 2) * 340.0,
                    y: bubble.origin.y + 160.0 + count(slot / 2) * 560.0,
                }
            },
        )
}
