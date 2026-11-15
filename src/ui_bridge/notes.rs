//! Canvas annotation callbacks and their presentation model.

use std::cell::RefCell;
use std::rc::Rc;

use slint::{ComponentHandle, SharedString};

use super::{AppState, convert, handler, view::sync};
use crate::model::{NOTE_HEIGHT, NOTE_WIDTH, NoteId};
use crate::ui::{self, AppWindow, Bridge};

impl AppState {
    fn note_visible(&self, note: &crate::model::Note) -> bool {
        match self.navigation.scope {
            crate::model::Scope::Overview => true,
            crate::model::Scope::Machine(id) => {
                note.device == Some(id)
                    || note
                        .device
                        .and_then(|device| self.network.device(device))
                        .is_some_and(|device| device.host == Some(id))
            }
            crate::model::Scope::Bubble(group) => self.arrangement.bubbles().iter().any(|bubble| {
                bubble.group == group && note.device.is_some_and(|id| bubble.members.contains(&id))
            }),
        }
    }

    pub(in crate::ui_bridge) fn visible_note_corners(
        &self,
    ) -> impl Iterator<Item = crate::model::Point> + '_ {
        self.notes
            .iter()
            .filter(|note| self.note_visible(note))
            .flat_map(crate::model::Note::corners)
    }

    fn link_note(&mut self, id: NoteId, linked: bool) {
        let device = if linked { self.selected_device() } else { None };
        if !linked || device.is_some() {
            self.notes.link(id, device);
        }
    }
}

pub(super) fn connect(ui: &AppWindow, state: &Rc<RefCell<AppState>>) {
    let bridge = ui.global::<Bridge<'_>>();
    let add = handler(ui, state, |st, (x, y): (i32, i32)| {
        let previous = st.notes.iter().last().map(|note| note.id);
        st.notes.add(
            x.saturating_sub(i32::from(NOTE_WIDTH) / 2),
            y.saturating_sub(i32::from(NOTE_HEIGHT) / 2),
        );
        let target = match st.navigation.scope {
            crate::model::Scope::Machine(device) => Some(device),
            crate::model::Scope::Overview => None,
            crate::model::Scope::Bubble(_) => st.selected_device(),
        };
        let added = st
            .notes
            .iter()
            .last()
            .map(|note| note.id)
            .filter(|id| Some(*id) != previous);
        if let (Some(device), Some(id)) = (target, added) {
            st.notes.link(id, Some(device));
        }
    });
    bridge.on_add_map_note(move |x, y| add((x, y)));
    let edit = handler(ui, state, |st, (id, text): (i32, SharedString)| {
        if let Ok(id) = u32::try_from(id) {
            st.notes.edit(NoteId(id), &text);
        }
    });
    bridge.on_edit_map_note(move |id, text| edit((id, text)));
    let move_to = handler(ui, state, |st, (id, x, y)| {
        if let Ok(id) = u32::try_from(id) {
            st.notes.move_to(NoteId(id), x, y);
        }
    });
    bridge.on_move_map_note(move |id, x, y| move_to((id, x, y)));
    bridge.on_delete_map_note(handler(ui, state, |st, id| {
        if let Ok(id) = u32::try_from(id) {
            st.notes.remove(NoteId(id));
        }
    }));
    bridge.on_colour_map_note(handler(ui, state, |st, id| {
        if let Ok(id) = u32::try_from(id) {
            st.notes.recolour(NoteId(id));
        }
    }));
    let link = handler(ui, state, |st, (id, linked): (i32, bool)| {
        if let Ok(id) = u32::try_from(id) {
            st.link_note(NoteId(id), linked);
        }
    });
    bridge.on_link_map_note(move |id, linked| link((id, linked)));
}

pub(super) fn push(bridge: &Bridge<'_>, state: &AppState) {
    let rows = state
        .notes
        .iter()
        .filter(|note| state.note_visible(note))
        .map(|note| ui::MapNote {
            id: i32::try_from(note.id.0).unwrap_or_default(),
            text: note.text.as_str().into(),
            device_id: note.device.map_or(-1, convert::ui_id),
            device_name: note
                .device
                .and_then(|id| state.network.device(id))
                .map_or("", |device| device.name.as_str())
                .into(),
            x: note.x,
            y: note.y,
            width: i32::from(NOTE_WIDTH),
            height: i32::from(NOTE_HEIGHT),
            colour: convert::colour(Some(note.colour)),
        })
        .collect();
    if let Some(model) = sync(&bridge.get_map_notes(), rows) {
        bridge.set_map_notes(model);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CardId, DeviceId};
    use crate::ui_bridge::Selection;

    #[test]
    fn linking_uses_the_card_owner_and_unlinking_needs_no_selection() {
        let mut state = AppState::new(crate::mock_data::network());
        state.notes.add(10, 20);
        let id = state.notes.iter().next().unwrap().id;
        for selection in [Selection::Card(CardId(5)), Selection::MapCard(CardId(5))] {
            state.selected = Some(selection);
            state.link_note(id, true);
            assert_eq!(state.notes.iter().next().unwrap().device, Some(DeviceId(5)));
            state.selected = None;
            state.link_note(id, true);
            assert_eq!(state.notes.iter().next().unwrap().device, Some(DeviceId(5)));
            state.link_note(id, false);
            assert_eq!(state.notes.iter().next().unwrap().device, None);
        }
    }
}
