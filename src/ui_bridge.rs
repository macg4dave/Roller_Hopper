//! Connects the Slint UI to the model: pushes state into the `Bridge` global and handles the
//! callbacks it raises. Rust owns the data; after every change the affected views are re-sent.
//! Rust sends data rather than wording, so all user-visible text can be translated in Slint.
//!
//! This module owns the state, the selection and the list's search, filter and folding. The
//! rest is split by area: [`edit`] handles editing, [`map`] the topology map, [`discovery`] the
//! discovery page's scan, [`ai_import`] its Import with AI, [`project`] the project file,
//! [`view`] sends the state to the UI, [`convert`] translates between model and UI types, and
//! [`icons`] reads the icon folder.

mod ai_import;
mod bubbles;
mod convert;
mod discovery;
mod edit;
mod i18n;
mod icons;
mod map;
mod notes;
mod project;
mod view;
mod workspace;

pub(crate) use convert::target_error;
pub(crate) use discovery::Running;
pub(crate) use i18n::select_language;
pub(crate) use view::sync;

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Receiver;

use slint::{ComponentHandle, SharedString, Weak};

use crate::ai::{Worker, WorkerEvent};
use crate::model::{
    Arrangement, AutoMapProposal, CardId, Connection, Device, DeviceId, Discovery, Network,
    NetworkCard, Positions, tree_layout,
};
use crate::project::Project;
use crate::ui::{AppWindow, Bridge};
use icons::Icons;
use map::Motion;

/// What is selected: a device, a card opened for editing from a list, or a map card whose
/// owning device is shown with that card first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Selection {
    Device(DeviceId),
    Card(CardId),
    MapCard(CardId),
}

/// Everything the window shows, owned by `main` and shared with the callbacks.
pub(crate) struct AppState {
    navigation: workspace::Navigation,
    network: Network,
    notes: crate::model::Notes,
    /// Where the layout puts each card, and the dragged one at the pointer.
    positions: Positions,
    /// Where each card is shown, on its way to its spot in `positions`.
    motion: Motion,
    /// How the user arranged cards down each trunk, until the layout is reset.
    arrangement: Arrangement,
    /// The card being dragged on the map, until it is dropped.
    dragging: Option<CardId>,
    /// Reconnection is deliberate; normal dragging only changes saved map positions.
    reconnect_cards: bool,
    /// The latest map edit, retained only for a guarded one-step undo.
    map_undo: Option<map::MapUndo>,
    /// The arrangement before a continuous bubble move or resize; committed on release.
    bubble_gesture: Option<Arrangement>,
    /// A deterministic topology proposal waiting for the user to review.
    auto_map: Option<AutoMapProposal>,
    /// The inferred links replaced by the latest applied proposal, for one-step undo.
    auto_map_undo: Option<Vec<Connection>>,
    selected: Option<Selection>,
    /// A card move that would remove the parent it leaves, until the user confirms it.
    pending_move: Option<edit::CardMove>,
    /// Devices whose group is folded up in the lists, hiding their cards.
    collapsed: HashSet<DeviceId>,
    query: String,
    /// The discovery page's run; runs that finish or are stopped count as scans.
    discovery: Discovery,
    /// Active IPv4 adapters; the selected one is primary for subnet and multicast discovery.
    discovery_adapters: Vec<crate::scan::Adapter>,
    primary_adapter: Option<usize>,
    scans: u32,
    /// Read from the icon folder by [`connect`], and again when the icon picker opens.
    icons: Icons,
    /// The file the project was opened from or last saved to; `None` until it is saved.
    file: Option<PathBuf>,
    /// The project as it was opened or last saved, which tells whether it has changed since.
    saved: Project,
    /// What waits on the answer to "save changes first?", while it is asked.
    unsaved_question: Option<project::Then>,
    /// A file operation that failed, shown until the user dismisses it.
    file_problem: Option<project::Problem>,
}

impl AppState {
    pub(crate) fn new(network: Network) -> Self {
        let arrangement = Arrangement::default();
        Self::with_project(
            Project {
                network,
                arrangement,
                notes: crate::model::Notes::default(),
            },
            None,
        )
    }

    /// The window's state for `project`, opened from `file`, with nothing changed yet.
    pub(crate) fn with_project(mut project: Project, file: Option<PathBuf>) -> Self {
        project.arrangement.retain(&project.network);
        project.arrangement.fit_workspace_bubbles(&project.network);
        let positions = tree_layout(&project.network, &project.arrangement);
        let saved = project.clone();
        let Project {
            network,
            arrangement,
            notes,
        } = project;
        Self {
            navigation: workspace::Navigation::default(),
            network,
            notes,
            motion: Motion::new(positions.clone()),
            positions,
            arrangement,
            dragging: None,
            reconnect_cards: false,
            map_undo: None,
            bubble_gesture: None,
            auto_map: None,
            auto_map_undo: None,
            selected: None,
            pending_move: None,
            collapsed: HashSet::new(),
            query: String::new(),
            discovery: Discovery::default(),
            discovery_adapters: Vec::new(),
            primary_adapter: None,
            scans: 0,
            icons: Icons::default(),
            file,
            saved,
            unsaved_question: None,
            file_problem: None,
        }
    }

    /// The selected device, or the device of the selected card.
    fn selected_device(&self) -> Option<DeviceId> {
        match self.selected? {
            Selection::Device(id) => Some(id),
            Selection::Card(card) | Selection::MapCard(card) => {
                self.network.card_owner(card).map(|d| d.id)
            }
        }
    }

    fn selected_card(&self) -> Option<CardId> {
        match self.selected? {
            Selection::Card(card) => Some(card),
            Selection::Device(_) | Selection::MapCard(_) => None,
        }
    }

    fn featured_card(&self) -> Option<CardId> {
        match self.selected? {
            Selection::MapCard(card) => Some(card),
            Selection::Device(_) | Selection::Card(_) => None,
        }
    }

    /// Edits the selected card.
    fn edit_selected_card(&mut self, edit: impl FnOnce(&mut NetworkCard)) {
        if let Some(card) = self.selected_card().and_then(|c| self.network.card_mut(c)) {
            edit(card);
        }
    }

    /// Edits the selected device, or the device of the selected card.
    fn edit_selected(&mut self, edit: impl FnOnce(&mut Device)) {
        if let Some(device) = self
            .selected_device()
            .and_then(|id| self.network.device_mut(id))
        {
            edit(device);
        }
    }

    /// Folds a device's group up in the lists, or opens it again.
    fn toggle_group(&mut self, id: DeviceId) {
        if !self.collapsed.remove(&id) {
            self.collapsed.insert(id);
        }
    }
}

/// Wires every `Bridge` callback to the state and shows the initial state. Import with AI uses
/// the shared AI `worker`, taking its `ai_events`.
pub(crate) fn connect(
    ui: &AppWindow,
    state: &Rc<RefCell<AppState>>,
    worker: Rc<Worker>,
    ai_events: Receiver<WorkerEvent>,
) {
    let bridge = ui.global::<Bridge<'_>>();
    bridge.on_select(handler(ui, state, |st, id| {
        st.selected = convert::device_id(id).map(Selection::Device);
    }));
    bridge.on_select_card(handler(ui, state, |st, id| {
        st.selected = convert::card_id(id).map(Selection::Card);
    }));
    bridge.on_select_map_card(handler(ui, state, |st, id| {
        st.selected = convert::card_id(id).map(Selection::MapCard);
    }));
    bridge.on_toggle_group(handler(ui, state, |st, id| {
        if let Some(id) = convert::device_id(id) {
            st.toggle_group(id);
        }
    }));
    bridge.on_search(handler(ui, state, |st, text: SharedString| {
        st.query = text.into();
    }));
    edit::connect(ui, state);
    map::connect(ui, state);
    bubbles::connect(ui, state);
    notes::connect(ui, state);
    workspace::connect(ui, state);
    discovery::connect(ui, state);
    ai_import::connect(ui, state, worker, ai_events);
    project::connect(ui, state);
    let (icons_ui, icons_state) = (ui.as_weak(), Rc::clone(state));
    bridge.on_refresh_icons(move || icons::refresh(&icons_ui, &icons_state));

    // Shows the initial state, with the icons.
    icons::refresh(&ui.as_weak(), state);
}

/// A callback that applies `change` with the callback's argument, then refreshes the window.
fn handler<A>(
    ui: &AppWindow,
    state: &Rc<RefCell<AppState>>,
    change: impl Fn(&mut AppState, A) + 'static,
) -> impl Fn(A) + 'static {
    let (ui, state) = (ui.as_weak(), Rc::clone(state));
    move |arg| update(&ui, &state, |st| change(st, arg))
}

/// Applies a change to the state, then re-sends it to the window (if it is still open).
fn update(ui: &Weak<AppWindow>, state: &RefCell<AppState>, change: impl FnOnce(&mut AppState)) {
    let Some(ui) = ui.upgrade() else { return };
    change(&mut state.borrow_mut());
    state.borrow_mut().validate_workspace();
    view::push(&ui, &state.borrow());
}

/// Shared by the tests of every area.
#[cfg(test)]
impl AppState {
    /// The sample network with the device `id` selected.
    fn with_selected(id: u32) -> Self {
        let mut state = Self::new(crate::mock_data::network());
        state.selected = Some(Selection::Device(DeviceId(id)));
        state
    }

    fn selected_role(&self) -> Option<crate::model::Role> {
        let device = self
            .selected_device()
            .and_then(|id| self.network.device(id));
        device.map(|d| d.role.clone())
    }

    /// Where a role sits in the role dropdown.
    fn role_index(&self, role: &crate::model::Role) -> usize {
        let roles = self.network.roles();
        roles.iter().position(|r| r == role).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock_data;

    #[test]
    fn a_group_folds_up_and_opens_again() {
        let mut state = AppState::new(mock_data::network());
        state.toggle_group(DeviceId(1));
        assert!(state.collapsed.contains(&DeviceId(1)));
        state.toggle_group(DeviceId(1));
        assert!(state.collapsed.is_empty());
    }
}
