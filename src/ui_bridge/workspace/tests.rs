//! Navigation and edit acceptance without running the UI or any remote operation.

use super::*;
use crate::model::DeviceId;

#[test]
fn returning_restores_selection_camera_and_each_views_placement() {
    let mut state = AppState::new(crate::mock_data::network());
    let selected = Some(Selection::Device(DeviceId(5)));
    state.selected = selected;
    let camera = Camera {
        pan: Point { x: 123.0, y: -45.0 },
        zoom: 0.75,
    };
    state.remember_camera(camera);
    let overview = state.workspace_scene();
    state.enter_scope(Scope::Machine(DeviceId(6)));
    let key = state.workspace_scene().nodes.first().unwrap().key;
    state.move_workspace_node(key, Point { x: 800.0, y: 100.0 });
    state.finish_workspace_move();
    let interior = state.workspace_scene();
    state.return_to(0);
    assert_eq!(state.navigation.scope, Scope::Overview);
    assert_eq!(state.selected, selected);
    assert_eq!(state.navigation.memories[&Scope::Overview].camera, camera);
    assert_eq!(state.workspace_scene(), overview);
    state.enter_scope(Scope::Machine(DeviceId(6)));
    assert_eq!(state.workspace_scene(), interior);
}

#[test]
fn moving_and_arranging_are_undoable_without_rewiring() {
    let mut state = AppState::new(crate::mock_data::network());
    let network = state.network.clone();
    let original = state.workspace_scene();
    let key = original.nodes.first().unwrap().key;
    state.move_workspace_node(key, Point { x: 900.0, y: 500.0 });
    state.finish_workspace_move();
    let moved = state.workspace_scene();
    assert_ne!(moved, original);
    assert_eq!(state.network, network);
    state.arrange_workspace();
    assert_eq!(state.workspace_scene(), original);
    state.undo_map_edit();
    assert_eq!(state.workspace_scene(), moved);
    state.move_workspace_node(key, Point { x: 0.0, y: 0.0 });
    state.cancel_workspace_move();
    assert_eq!(state.workspace_scene(), moved);
}

#[test]
fn an_invalid_wire_preserves_the_network_and_leaving_cancels_pending_wires() {
    let mut state = AppState::new(crate::mock_data::network());
    let card = state.network.devices()[0].cards[0].id;
    let second = state.network.add_card(DeviceId(1)).unwrap();
    state.network.card_mut(second).unwrap().interface_kind = crate::model::InterfaceKind::Virtual;
    let before = state.network.clone();
    state.wire_socket(card, RelationshipKind::Physical);
    state.wire_socket(second, RelationshipKind::Physical);
    assert_eq!(state.network, before);
    assert!(state.navigation.rejected);
    state.enter_scope(Scope::Machine(DeviceId(1)));
    assert_eq!(state.navigation.wire, None);
    state.wire_socket(card, RelationshipKind::VirtualPeer);
    state.wire_socket(second, RelationshipKind::VirtualPeer);
    assert!(state.network.relations_for(card).any(|r| r.card == second));
    state.undo_map_edit();
    assert_eq!(state.network, before);
}

#[test]
fn removing_the_open_machine_returns_to_the_overview() {
    let mut state = AppState::new(crate::mock_data::network());
    state.enter_scope(Scope::Machine(DeviceId(1)));
    state.network.remove_device(DeviceId(1));
    state.validate_workspace();
    assert_eq!(state.navigation.scope, Scope::Overview);
    assert_eq!(state.navigation.path.len(), 0);
}

#[test]
fn expanding_a_bubble_does_not_move_other_panels_and_undo_restores_every_view() {
    let mut state = AppState::with_project(crate::project::network_map().unwrap(), None);
    let before = state.workspace_scene();
    let arrangement = state.arrangement.clone();
    state.move_workspace_node(
        before.nodes.first().unwrap().key,
        Point {
            x: -300.0,
            y: -200.0,
        },
    );
    state.finish_workspace_move();
    let after = state.workspace_scene();
    for node in before.nodes.iter().skip(1) {
        assert_eq!(
            after
                .nodes
                .iter()
                .find(|candidate| candidate.key == node.key)
                .unwrap()
                .position,
            node.position
        );
    }
    state.undo_map_edit();
    assert_eq!(state.workspace_scene(), before);
    assert_eq!(state.arrangement, arrangement);
}

#[test]
fn a_live_inventory_change_cannot_retarget_a_node_move() {
    let mut state = AppState::with_project(crate::project::network_map().unwrap(), None);
    state.enter_scope(Scope::Machine(DeviceId(1)));
    let target = state
        .workspace_scene()
        .nodes
        .iter()
        .find(|node| matches!(node.key, NodeKey::Exterior(_)))
        .unwrap()
        .key;
    assert!(state.network.add_card(DeviceId(1)).is_some());
    let before = state.workspace_scene();
    let moved = Point {
        x: 1500.0,
        y: 250.0,
    };
    state.move_workspace_node(target, moved);
    state.finish_workspace_move();
    let after = state.workspace_scene();
    for node in &before.nodes {
        let expected = if node.key == target {
            moved
        } else {
            node.position
        };
        assert_eq!(
            after
                .nodes
                .iter()
                .find(|candidate| candidate.key == node.key)
                .unwrap()
                .position,
            expected
        );
    }
}
