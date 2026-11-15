//! Navigation and editing of nested views; the infrastructure remains in one network.

#[cfg(test)]
mod tests;
mod view;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use slint::ComponentHandle;

use super::{AppState, Selection, convert, handler};
use crate::model::{
    Arrangement, Camera, CardId, NodeKey, Point, RelationshipKind, Scope, WorkspaceScene,
};
use crate::ui::{AppWindow, Bridge};

pub(super) use view::push;

#[derive(Default)]
pub(super) struct Navigation {
    pub(in crate::ui_bridge) scope: Scope,
    path: Vec<Scope>,
    memories: HashMap<Scope, Memory>,
    epoch: i32,
    pub(in crate::ui_bridge) gesture: Option<Arrangement>,
    wire: Option<CardId>,
    rejected: bool,
}

#[derive(Clone, Copy)]
struct Memory {
    camera: Camera,
    selected: Option<Selection>,
}

impl AppState {
    fn workspace_scene(&self) -> WorkspaceScene {
        self.network
            .workspace_scene(self.navigation.scope, &self.arrangement)
    }

    fn remember_camera(&mut self, camera: Camera) {
        if crate::model::valid_position(camera.pan) && (0.1..=3.0).contains(&camera.zoom) {
            self.navigation.memories.insert(
                self.navigation.scope,
                Memory {
                    camera,
                    selected: self.selected,
                },
            );
        }
    }

    fn switch_scope(&mut self, scope: Scope) {
        self.cancel_workspace_move();
        self.cancel_drag();
        self.cancel_bubble_gesture();
        self.navigation.scope = scope;
        self.navigation.wire = None;
        self.navigation.rejected = false;
        self.selected = self
            .navigation
            .memories
            .get(&scope)
            .and_then(|memory| memory.selected);
        self.navigation.epoch = self.navigation.epoch.wrapping_add(1);
    }

    fn enter_scope(&mut self, scope: Scope) {
        if scope == self.navigation.scope || !scope.valid(&self.network) {
            return;
        }
        if let Some(index) = self
            .navigation
            .path
            .iter()
            .position(|previous| *previous == scope)
        {
            self.return_to(index);
            return;
        }
        self.navigation.path.push(self.navigation.scope);
        self.switch_scope(scope);
    }

    fn return_to(&mut self, index: usize) {
        if let Some(scope) = self.navigation.path.get(index).copied() {
            self.navigation.path.truncate(index);
            self.switch_scope(scope);
        }
    }

    pub(in crate::ui_bridge) fn validate_workspace(&mut self) {
        self.navigation
            .path
            .retain(|scope| scope.valid(&self.network));
        if !self.navigation.scope.valid(&self.network) {
            self.navigation.path.clear();
            self.switch_scope(Scope::Overview);
        }
    }

    fn move_workspace_node(&mut self, key: NodeKey, at: Point) {
        if !crate::model::valid_position(at) {
            return;
        }
        let scene = self.workspace_scene();
        let Some(node) = scene.nodes.iter().find(|node| node.key == key) else {
            return;
        };
        if node.position == at {
            return;
        }
        if self.navigation.gesture.is_none() {
            self.navigation.gesture = Some(self.arrangement.clone());
            for visible in &scene.nodes {
                self.arrangement.workspace.place(
                    self.navigation.scope,
                    visible.key,
                    visible.position,
                );
            }
        }
        self.arrangement
            .workspace
            .place(self.navigation.scope, node.key, at);
        if self.navigation.scope == Scope::Overview {
            self.arrangement.fit_workspace_bubbles(&self.network);
        }
    }

    fn finish_workspace_move(&mut self) {
        if let Some(before) = self.navigation.gesture.take() {
            self.remember_map_edit(self.network.clone(), before);
        }
    }

    fn cancel_workspace_move(&mut self) {
        if let Some(before) = self.navigation.gesture.take() {
            self.arrangement = before;
        }
    }

    fn arrange_workspace(&mut self) {
        self.cancel_workspace_move();
        let before = self.arrangement.clone();
        let grouped: Vec<_> = self
            .workspace_scene()
            .nodes
            .into_iter()
            .filter(|node| {
                self.navigation.scope == Scope::Overview
                    && self
                        .arrangement
                        .bubbles()
                        .iter()
                        .any(|bubble| bubble.members.contains(&node.device))
            })
            .collect();
        self.arrangement.workspace.reset(self.navigation.scope);
        for node in grouped {
            self.arrangement
                .workspace
                .place(Scope::Overview, node.key, node.position);
        }
        self.remember_map_edit(self.network.clone(), before);
    }

    fn wire_socket(&mut self, card: CardId, relationship: RelationshipKind) {
        if !self
            .workspace_scene()
            .nodes
            .iter()
            .any(|node| node.cards.contains(&card))
        {
            return;
        }
        self.navigation.rejected = false;
        let Some(from) = self.navigation.wire else {
            self.navigation.wire = Some(card);
            return;
        };
        if from == card {
            self.navigation.wire = None;
            return;
        }
        if !self.network.workspace_can_wire(from, card, relationship) {
            self.navigation.rejected = true;
            return;
        }
        let before = self.network.clone();
        let changed = match relationship {
            RelationshipKind::Physical => self.network.relate_card(card, Some(from), relationship),
            RelationshipKind::VirtualPeer
            | RelationshipKind::BridgeMember
            | RelationshipKind::Routed => self.network.add_relation(card, from, relationship),
        };
        if changed {
            self.navigation.wire = None;
            self.remember_map_edit(before, self.arrangement.clone());
        } else {
            self.navigation.rejected = true;
        }
    }
}

pub(super) fn connect(ui: &AppWindow, state: &Rc<RefCell<AppState>>) {
    connect_navigation(ui, state);
    connect_editing(ui, state);
}

fn connect_navigation(ui: &AppWindow, state: &Rc<RefCell<AppState>>) {
    let bridge = ui.global::<Bridge<'_>>();
    bridge.on_open_workspace_device(handler(ui, state, |st, id| {
        if let Some(device) = convert::device_id(id) {
            st.enter_scope(Scope::Machine(device));
        }
    }));
    bridge.on_workspace_back(handler(ui, state, |st, index| {
        st.return_to(convert::index(index));
    }));
    bridge.on_enter_bubble(handler(ui, state, |st, index| {
        let group = st
            .network
            .groups()
            .iter()
            .nth(convert::index(index))
            .map(|(id, _)| id);
        if let Some(group) = group {
            st.enter_scope(Scope::Bubble(group));
        }
    }));
    let remember = handler(ui, state, |st, (x, y, zoom)| {
        st.remember_camera(Camera {
            pan: Point { x, y },
            zoom,
        });
    });
    bridge.on_remember_workspace_camera(move |x, y, zoom| remember((x, y, zoom)));
}

fn connect_editing(ui: &AppWindow, state: &Rc<RefCell<AppState>>) {
    let bridge = ui.global::<Bridge<'_>>();
    let move_node = handler(ui, state, |st, (kind, id, x, y)| {
        let key = match kind {
            crate::ui::WorkspaceKind::Machine => convert::device_id(id).map(NodeKey::Machine),
            crate::ui::WorkspaceKind::Interface => convert::card_id(id).map(NodeKey::Interface),
            crate::ui::WorkspaceKind::Exterior => convert::card_id(id).map(NodeKey::Exterior),
        };
        if let Some(key) = key {
            st.move_workspace_node(key, Point { x, y });
        }
    });
    bridge.on_move_workspace_node(move |kind, id, x, y| move_node((kind, id, x, y)));
    let move_card = handler(ui, state, |st, (id, x, y)| {
        let Some(card) = convert::card_id(id) else {
            return;
        };
        let key = st
            .workspace_scene()
            .nodes
            .iter()
            .find(|node| node.cards.contains(&card))
            .map(|node| node.key);
        if let Some(key) = key {
            st.move_workspace_node(key, Point { x, y });
        }
    });
    bridge.on_move_workspace_card(move |id, x, y| move_card((id, x, y)));
    let finish = handler(ui, state, |st, ()| st.finish_workspace_move());
    bridge.on_finish_workspace_move(move || finish(()));
    let cancel = handler(ui, state, |st, ()| st.cancel_workspace_move());
    bridge.on_cancel_workspace_move(move || cancel(()));
    let arrange = handler(ui, state, |st, ()| st.arrange_workspace());
    bridge.on_arrange_workspace(move || arrange(()));
    let wire = handler(ui, state, |st, (id, kind)| {
        if let (Some(card), Some(relationship)) = (
            convert::card_id(id),
            RelationshipKind::ALL.get(convert::index(kind)),
        ) {
            st.wire_socket(card, *relationship);
        }
    });
    bridge.on_workspace_socket(move |id, kind| wire((id, kind)));
    let cancel_wire = handler(ui, state, |st, ()| {
        st.navigation.wire = None;
        st.navigation.rejected = false;
    });
    bridge.on_cancel_workspace_wire(move || cancel_wire(()));
}
