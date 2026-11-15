//! Saved placement and camera per scope, independent of network links and other views.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::{NodeKey, Scope};
use crate::model::{Network, Point, valid_position};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct Camera {
    pub(crate) pan: Point,
    pub(crate) zoom: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Placement {
    key: NodeKey,
    at: Point,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct ViewLayout {
    scope: Scope,
    placements: Vec<Placement>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct WorkspaceLayout(Vec<ViewLayout>);

impl WorkspaceLayout {
    pub(crate) fn position(&self, scope: Scope, key: NodeKey) -> Option<Point> {
        self.0
            .iter()
            .find(|view| view.scope == scope)?
            .placements
            .iter()
            .find(|p| p.key == key)
            .map(|p| p.at)
    }

    pub(crate) fn place(&mut self, scope: Scope, key: NodeKey, at: Point) {
        if !valid_position(at) {
            return;
        }
        if let Some(view) = self.0.iter_mut().find(|view| view.scope == scope) {
            if let Some(placement) = view.placements.iter_mut().find(|p| p.key == key) {
                placement.at = at;
            } else {
                view.placements.push(Placement { key, at });
            }
        } else {
            self.0.push(ViewLayout {
                scope,
                placements: vec![Placement { key, at }],
            });
        }
    }

    pub(crate) fn reset(&mut self, scope: Scope) {
        self.0.retain(|view| view.scope != scope);
    }

    pub(crate) fn remove(&mut self, scope: Scope, key: NodeKey) {
        for view in self.0.iter_mut().filter(|view| view.scope == scope) {
            view.placements.retain(|placement| placement.key != key);
        }
        self.0.retain(|view| !view.placements.is_empty());
    }

    pub(crate) fn retain(&mut self, network: &Network) {
        let mut scopes = HashSet::new();
        self.0.retain_mut(|view| {
            if !view.scope.valid(network) || !scopes.insert(view.scope) {
                return false;
            }
            let mut keys = HashSet::new();
            view.placements.retain(|p| {
                let exists = match p.key {
                    NodeKey::Machine(id) => network.device(id).is_some(),
                    NodeKey::Interface(id) | NodeKey::Exterior(id) => network.card(id).is_some(),
                };
                exists && valid_position(p.at) && keys.insert(p.key)
            });
            !view.placements.is_empty()
        });
    }
}

impl Scope {
    pub(crate) fn valid(self, network: &Network) -> bool {
        match self {
            Self::Overview => true,
            Self::Bubble(id) => network.groups().contains(id),
            Self::Machine(id) => network.device(id).is_some(),
        }
    }
}
