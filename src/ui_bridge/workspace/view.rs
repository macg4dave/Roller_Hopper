//! Projects nested panels, typed sockets, wires and navigation into Slint data.

use slint::{Model, ModelRc, VecModel};

use super::{AppState, NodeKey, Scope, convert};
use crate::model::{ConnectionKind, WorkspaceEdge, WorkspaceNode};
use crate::ui::{self, Bridge, Labels};
use crate::ui_bridge::view::sync;

pub(in crate::ui_bridge) fn push(bridge: &Bridge<'_>, labels: &Labels<'_>, state: &AppState) {
    let scene = state.workspace_scene();
    let previous = bridge.get_workspace_panels();
    let panels = scene
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            let mut panel = panel(state, labels, node)?;
            if let Some(old) = previous.row_data(index).filter(|old| {
                old.device == panel.device && old.card == panel.card && old.kind == panel.kind
            }) {
                let ports = panel.ports.iter().collect();
                panel.ports = sync(&old.ports, ports).unwrap_or(old.ports);
            }
            Some(panel)
        })
        .collect();
    if let Some(model) = sync(&bridge.get_workspace_panels(), panels) {
        bridge.set_workspace_panels(model);
    }
    push_wires(bridge, labels, state, &scene);
    push_boundaries(bridge, labels, state, &scene);
    bridge.set_workspace_bounds(convert::bounds(
        scene
            .nodes
            .iter()
            .flat_map(WorkspaceNode::corners)
            .chain(state.visible_note_corners())
            .chain(
                state
                    .arrangement
                    .bubbles()
                    .iter()
                    .filter(|_| state.navigation.scope == Scope::Overview)
                    .flat_map(crate::model::Bubble::corners),
            ),
    ));
    push_navigation(bridge, labels, state);
    bridge.set_workspace_container(convert::bounds(
        scene
            .nodes
            .iter()
            .filter(|node| !matches!(node.key, NodeKey::Exterior(_)))
            .flat_map(WorkspaceNode::corners),
    ));
}

fn push_boundaries(
    bridge: &Bridge<'_>,
    labels: &Labels<'_>,
    state: &AppState,
    scene: &crate::model::WorkspaceScene,
) {
    let mut boundaries = Vec::new();
    for (card, at) in scene.edges.iter().filter_map(|edge| edge.boundary) {
        if boundaries
            .iter()
            .any(|port: &ui::WorkspaceBoundary| port.card == convert::ui_card_id(card))
        {
            continue;
        }
        let Some(owner) = state.network.card_owner(card) else {
            continue;
        };
        if let Some(port) = port(state, labels, card, owner.id) {
            boundaries.push(ui::WorkspaceBoundary {
                card: port.card,
                name: port.name,
                x: at.x,
                y: at.y,
                pending: port.pending,
            });
        }
    }
    if let Some(model) = sync(&bridge.get_workspace_boundaries(), boundaries) {
        bridge.set_workspace_boundaries(model);
    }
}

fn push_wires(
    bridge: &Bridge<'_>,
    labels: &Labels<'_>,
    state: &AppState,
    scene: &crate::model::WorkspaceScene,
) {
    let wires = scene
        .edges
        .iter()
        .map(|edge| {
            let a = edge.from;
            let b = edge.to;
            let owner = state.network.card_owner(edge.connection.upstream);
            let style = crate::ui_bridge::map::lines::relationship_style(
                edge.connection.relationship,
                owner
                    .map(|device| state.network.line_style(device))
                    .unwrap_or_default(),
            );
            let relationship = convert::relationship(edge.connection.relationship);
            ui::WorkspaceWire {
                commands: if matches!(
                    style,
                    crate::model::LineStyle::Solid | crate::model::LineStyle::Thick
                ) {
                    wire_commands(edge)
                } else {
                    crate::ui_bridge::map::lines::path(style, &wire_points(edge))
                }
                .into(),
                relationship,
                thick: style == crate::model::LineStyle::Thick,
                colour: convert::colour(
                    owner
                        .filter(|_| {
                            edge.connection.relationship == crate::model::RelationshipKind::Physical
                        })
                        .and_then(|device| state.network.colour(device)),
                ),
                inferred: edge.connection.kind == ConnectionKind::Inferred,
                selected: [edge.connection.upstream, edge.connection.downstream]
                    .iter()
                    .any(|card| {
                        state
                            .selected_card()
                            .or_else(|| state.featured_card())
                            .map_or_else(
                                || {
                                    state
                                        .network
                                        .card_owner(*card)
                                        .is_some_and(|d| Some(d.id) == state.selected_device())
                                },
                                |selected| selected == *card,
                            )
                    }),
                label: labels.invoke_relationship(relationship),
                x: f32::midpoint(a.x, b.x),
                y: f32::midpoint(a.y, b.y),
            }
        })
        .collect();
    if let Some(model) = sync(&bridge.get_workspace_wires(), wires) {
        bridge.set_workspace_wires(model);
    }
}

fn wire_commands(edge: &WorkspaceEdge) -> String {
    let points = wire_points(edge);
    let segments = points
        .windows(2)
        .filter_map(|pair| {
            let (&a, &b) = (pair.first()?, pair.last()?);
            let bend = ((b.x - a.x).abs() / 2.0).max(60.0);
            let sign = if b.x < a.x { -1.0 } else { 1.0 };
            let end_bend = if (a.x - b.x).abs() < f32::EPSILON {
                b.x + bend
            } else {
                b.x - sign * bend
            };
            Some(format!(
                "C {} {}, {} {}, {} {}",
                a.x + sign * bend,
                a.y,
                end_bend,
                b.y,
                b.x,
                b.y
            ))
        })
        .collect::<Vec<_>>()
        .join(" ");
    format!("M {} {} {segments}", edge.from.x, edge.from.y)
}

fn wire_points(edge: &WorkspaceEdge) -> Vec<crate::model::Point> {
    std::iter::once(edge.from)
        .chain(edge.boundary.map(|(_, at)| at))
        .chain(std::iter::once(edge.to))
        .collect()
}

fn panel(
    state: &AppState,
    labels: &Labels<'_>,
    node: &WorkspaceNode,
) -> Option<ui::WorkspacePanel> {
    let device = state.network.device(node.device)?;
    let card = match node.key {
        NodeKey::Machine(_) => None,
        NodeKey::Interface(id) | NodeKey::Exterior(id) => state.network.card(id),
    };
    let kind = match node.key {
        NodeKey::Machine(_) => ui::WorkspaceKind::Machine,
        NodeKey::Interface(_) => ui::WorkspaceKind::Interface,
        NodeKey::Exterior(_) => ui::WorkspaceKind::Exterior,
    };
    let name = match card {
        None => labels.invoke_device_name(device.name.as_str().into()),
        Some(card) if kind == ui::WorkspaceKind::Interface => labels.invoke_card_name(
            card.name.as_str().into(),
            crate::ui_bridge::view::cards::index_of(device, card.id),
        ),
        Some(card) => labels.invoke_card_of(
            device.name.as_str().into(),
            card.name.as_str().into(),
            crate::ui_bridge::view::cards::index_of(device, card.id),
        ),
    };
    Some(ui::WorkspacePanel {
        device: convert::ui_id(device.id),
        card: card.map_or(-1, |c| convert::ui_card_id(c.id)),
        kind,
        name,
        detail: convert::role_label(labels, &state.network, &device.role),
        hostname: device.hostname.as_deref().unwrap_or_default().into(),
        icon: card.map_or_else(
            || state.icons.image(&state.network.icon(device)),
            |card| state.icons.image(&card.icon),
        ),
        colour: convert::colour(state.network.colour(device)),
        selected: state.selected_device() == Some(device.id),
        dimmed: !device.matches(&state.query),
        x: node.position.x,
        y: node.position.y,
        width: WorkspaceNode::WIDTH,
        height: node.height(),
        ports: ModelRc::new(VecModel::from(
            node.cards
                .iter()
                .filter_map(|id| port(state, labels, *id, node.device))
                .collect::<Vec<_>>(),
        )),
    })
}

fn port(
    state: &AppState,
    labels: &Labels<'_>,
    id: crate::model::CardId,
    panel_owner: crate::model::DeviceId,
) -> Option<ui::WorkspacePort> {
    let card = state.network.card(id)?;
    let device = state.network.card_owner(id)?;
    let index = crate::ui_bridge::view::cards::index_of(device, id);
    Some(ui::WorkspacePort {
        card: convert::ui_card_id(id),
        name: if panel_owner == device.id {
            labels.invoke_card_name(card.name.as_str().into(), index)
        } else {
            labels.invoke_card_of(
                device.name.as_str().into(),
                card.name.as_str().into(),
                index,
            )
        },
        address: convert::ip(card),
        mac: convert::mac(card),
        segment: state
            .network
            .memberships()
            .iter()
            .filter(|member| member.card == id)
            .filter_map(|member| {
                state
                    .network
                    .segments()
                    .iter()
                    .find(|segment| segment.id == member.segment)
            })
            .map(|segment| {
                labels
                    .invoke_workspace_segment(
                        segment.name.as_str().into(),
                        segment
                            .vlan
                            .map(|vlan| vlan.to_string())
                            .unwrap_or_default()
                            .into(),
                    )
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join(", ")
            .into(),
        kind: convert::interface_kind(card.interface_kind),
        pending: state.navigation.wire == Some(id),
    })
}

fn push_navigation(bridge: &Bridge<'_>, labels: &Labels<'_>, state: &AppState) {
    let nav = &state.navigation;
    let crumbs = nav
        .path
        .iter()
        .chain(std::iter::once(&nav.scope))
        .map(|scope| ui::WorkspaceCrumb {
            name: scope_name(state, labels, *scope),
            overview: *scope == Scope::Overview,
        })
        .collect();
    if let Some(model) = sync(&bridge.get_workspace_path(), crumbs) {
        bridge.set_workspace_path(model);
    }
    let camera = nav.memories.get(&nav.scope).map(|memory| memory.camera);
    bridge.set_workspace_title(scope_name(state, labels, nav.scope));
    bridge.set_workspace_has_camera(camera.is_some());
    if let Some(camera) = camera {
        bridge.set_workspace_pan_x(camera.pan.x);
        bridge.set_workspace_pan_y(camera.pan.y);
        bridge.set_workspace_zoom(camera.zoom);
    }
    bridge.set_workspace_overview(nav.scope == Scope::Overview);
    bridge.set_workspace_wiring(nav.wire.is_some());
    bridge.set_workspace_rejected(nav.rejected);
    bridge.set_workspace_can_note(match nav.scope {
        Scope::Overview | Scope::Machine(_) => true,
        Scope::Bubble(group) => state.arrangement.bubbles().iter().any(|bubble| {
            bubble.group == group
                && state
                    .selected_device()
                    .is_some_and(|id| bubble.members.contains(&id))
        }),
    });
    // Set last: the UI restores the camera only after the destination scene is ready.
    bridge.set_workspace_epoch(nav.epoch);
}

fn scope_name(state: &AppState, labels: &Labels<'_>, scope: Scope) -> slint::SharedString {
    match scope {
        Scope::Overview => slint::SharedString::default(),
        Scope::Machine(id) => state
            .network
            .device(id)
            .map_or_else(slint::SharedString::default, |device| {
                device.name.as_str().into()
            }),
        Scope::Bubble(id) => state
            .network
            .groups()
            .iter()
            .find(|(group, _)| *group == id)
            .map_or_else(slint::SharedString::default, |(_, name)| {
                convert::group_label(labels, name)
            }),
    }
}
