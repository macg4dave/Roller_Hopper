//! Acceptance tests for containment projections, canonical endpoints and independent placement.

use super::*;
use crate::model::{Arrangement, Network};

fn fixture() -> (Network, Arrangement, DeviceId) {
    let project = crate::project::network_map().unwrap();
    let host = project
        .network
        .devices()
        .iter()
        .find(|d| d.name == "Example host")
        .unwrap()
        .id;
    (project.network, project.arrangement, host)
}

#[test]
fn overview_collapses_guests_and_interior_retains_their_real_interfaces() {
    let (network, arrangement, host) = fixture();
    let before = network.clone();
    let overview = network.workspace_scene(Scope::Overview, &arrangement);
    assert_eq!(
        overview.nodes.len(),
        network
            .devices()
            .iter()
            .filter(|d| d.host.is_none())
            .count()
    );
    assert!(
        overview
            .nodes
            .iter()
            .any(|n| n.key == NodeKey::Machine(host))
    );
    let interior = network.workspace_scene(Scope::Machine(host), &arrangement);
    for guest in network.devices().iter().filter(|d| d.host == Some(host)) {
        assert!(
            !overview
                .nodes
                .iter()
                .any(|n| n.key == NodeKey::Machine(guest.id))
        );
        let node = interior
            .nodes
            .iter()
            .find(|n| n.key == NodeKey::Machine(guest.id))
            .unwrap();
        assert!(guest.cards.iter().all(|card| node.cards.contains(&card.id)));
    }
    for card in &network.device(host).unwrap().cards {
        assert!(
            interior
                .nodes
                .iter()
                .any(|n| n.key == NodeKey::Interface(card.id))
        );
    }
    assert_eq!(network, before, "projections do not mutate infrastructure");
}

#[test]
fn exterior_nodes_preserve_the_same_connection_as_the_overview() {
    let (network, arrangement, host) = fixture();
    let overview = network.workspace_scene(Scope::Overview, &arrangement);
    let interior = network.workspace_scene(Scope::Machine(host), &arrangement);
    let exterior: Vec<_> = interior
        .nodes
        .iter()
        .filter(|n| matches!(n.key, NodeKey::Exterior(_)))
        .collect();
    assert_ne!(exterior.len(), 0);
    for edge in interior.edges.iter().filter(|edge| {
        exterior.iter().any(|n| {
            n.cards.contains(&edge.connection.upstream)
                || n.cards.contains(&edge.connection.downstream)
        })
    }) {
        assert!(
            overview
                .edges
                .iter()
                .any(|other| other.connection == edge.connection)
        );
        let (card, at) = edge.boundary.unwrap();
        assert!(interior.nodes.iter().any(|node| !matches!(node.key, NodeKey::Exterior(_)) && node.cards.contains(&card)));
        assert!(crate::model::valid_position(at));
    }
    assert!(
        interior
            .edges
            .iter()
            .all(|edge| network.card(edge.connection.upstream).is_some()
                && network.card(edge.connection.downstream).is_some())
    );
}

#[test]
fn infrastructure_cycles_survive_projection() {
    let mut network = crate::mock_data::network();
    let (first, second) = (CardId(1), CardId(2));
    assert!(network.add_relation(first, second, crate::model::RelationshipKind::Routed));
    assert!(network.add_relation(second, first, crate::model::RelationshipKind::VirtualPeer));
    let scene = network.workspace_scene(Scope::Overview, &Arrangement::default());
    let directions: Vec<_> = scene
        .edges
        .iter()
        .filter(|edge| edge.connection.relationship != crate::model::RelationshipKind::Physical)
        .map(|edge| (edge.connection.upstream, edge.connection.downstream))
        .collect();
    assert!(directions.contains(&(first, second)));
    assert!(directions.contains(&(second, first)));
}

#[test]
fn internal_views_do_not_draw_relationships_between_exterior_nodes() {
    let (mut network, arrangement, host) = fixture();
    let relation = (CardId(25), CardId(26));
    assert!(network.add_relation(
        relation.0,
        relation.1,
        crate::model::RelationshipKind::Routed
    ));
    let scene = network.workspace_scene(Scope::Machine(host), &arrangement);
    assert!(
        scene
            .nodes
            .iter()
            .any(|node| node.key == NodeKey::Exterior(relation.0))
    );
    assert!(
        scene
            .nodes
            .iter()
            .any(|node| node.key == NodeKey::Exterior(relation.1))
    );
    assert!(
        !scene
            .edges
            .iter()
            .any(|edge| edge.connection.upstream == relation.1
                && edge.connection.downstream == relation.0)
    );
}

#[test]
fn bubble_views_keep_membership_distinct_from_machine_containment() {
    let (network, arrangement, host) = fixture();
    let bubble = arrangement
        .bubbles()
        .iter()
        .find(|bubble| bubble.members.contains(&host))
        .unwrap();
    let scene = network.workspace_scene(Scope::Bubble(bubble.group), &arrangement);
    assert!(
        scene
            .nodes
            .iter()
            .any(|node| node.key == NodeKey::Machine(host))
    );
    assert!(
        scene
            .nodes
            .iter()
            .any(|node| matches!(node.key, NodeKey::Exterior(_)))
    );
    for guest in network
        .devices()
        .iter()
        .filter(|device| device.host == Some(host))
    {
        assert!(
            !scene
                .nodes
                .iter()
                .any(|node| node.key == NodeKey::Machine(guest.id))
        );
    }
}

#[test]
fn moving_an_interior_node_does_not_move_its_overview_or_change_links() {
    let (network, mut arrangement, host) = fixture();
    let overview = network.workspace_scene(Scope::Overview, &arrangement);
    let scope = Scope::Machine(host);
    let interior = network.workspace_scene(scope, &arrangement);
    let node = interior.nodes.first().unwrap();
    let moved = Point {
        x: -120.0,
        y: 340.0,
    };
    arrangement.workspace.place(scope, node.key, moved);
    assert_eq!(
        network.workspace_scene(Scope::Overview, &arrangement),
        overview
    );
    assert_eq!(
        network
            .workspace_scene(scope, &arrangement)
            .nodes
            .first()
            .unwrap()
            .position,
        moved
    );
    let encoded = serde_json::to_vec(&arrangement).unwrap();
    let restored: Arrangement = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(
        network.workspace_scene(scope, &restored),
        network.workspace_scene(scope, &arrangement)
    );
}

#[test]
#[ignore = "reads private projects under the ignored site folder; run locally for acceptance"]
fn local_private_workspace_projects() {
    let mut folders = vec![std::path::PathBuf::from("site")];
    let mut projects = 0;
    let mut scopes = 0;
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            if !path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().ends_with(".rhopper.json"))
            {
                continue;
            }
            let project = crate::project::read(&path);
            assert!(project.is_ok(), "a private project could not be opened");
            let project = project.unwrap();
            for scope in std::iter::once(Scope::Overview).chain(
                project
                    .network
                    .devices()
                    .iter()
                    .map(|d| Scope::Machine(d.id)),
            ) {
                let scene = project.network.workspace_scene(scope, &project.arrangement);
                let keys: std::collections::HashSet<_> =
                    scene.nodes.iter().map(|node| node.key).collect();
                assert_eq!(keys.len(), scene.nodes.len(), "a view duplicated an entity");
                assert!(
                    scene.edges.iter().all(|edge| [edge.from, edge.to]
                        .into_iter()
                        .all(crate::model::valid_position)),
                    "an edge has invalid geometry"
                );
                scopes += 1;
            }
            projects += 1;
        }
    }
    assert_ne!(projects, 0, "no private projects were available");
    std::fs::write(
        "site/workspace-acceptance.txt",
        format!("Private acceptance: {projects} projects and {scopes} scopes checked\n"),
    )
    .unwrap();
}
