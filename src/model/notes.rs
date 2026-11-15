//! Canvas annotations with optional canonical device links, saved independently of topology.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::{DeviceId, GroupColour, Network, Point, fresh_ids};

pub(crate) const NOTE_WIDTH: i16 = 280;
pub(crate) const NOTE_HEIGHT: i16 = 220;
const MAX_NOTES: usize = 1_000;
const MAX_TEXT: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct NoteId(pub(crate) u32);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Note {
    pub(crate) id: NoteId,
    pub(crate) text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) device: Option<DeviceId>,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) colour: GroupColour,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Notes(Vec<Note>);

impl Notes {
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Note> {
        self.0.iter()
    }

    pub(crate) fn add(&mut self, x: i32, y: i32) {
        if self.0.len() >= MAX_NOTES {
            return;
        }
        if let Some(id) =
            fresh_ids(self.0.iter().map(|n| n.id.0), 1).and_then(|ids| ids.first().copied())
        {
            self.0.push(Note {
                id: NoteId(id),
                text: String::new(),
                device: None,
                x,
                y,
                colour: GroupColour::Yellow,
            });
        }
    }

    pub(crate) fn edit(&mut self, id: NoteId, text: &str) {
        if let Some(note) = self.0.iter_mut().find(|n| n.id == id) {
            text.clone_into(&mut note.text);
        }
    }

    /// A note references the canonical device, independently of any of its map cards.
    pub(crate) fn link(&mut self, id: NoteId, device: Option<DeviceId>) {
        if let Some(note) = self.0.iter_mut().find(|note| note.id == id) {
            note.device = device;
        }
    }

    /// Removing a device preserves its annotations as free-standing notes.
    pub(crate) fn detach(&mut self, device: DeviceId) {
        for note in self.0.iter_mut().filter(|note| note.device == Some(device)) {
            note.device = None;
        }
    }

    pub(crate) fn links_valid(&self, network: &Network) -> bool {
        self.0
            .iter()
            .all(|note| note.device.is_none_or(|id| network.device(id).is_some()))
    }

    pub(crate) fn move_to(&mut self, id: NoteId, x: i32, y: i32) {
        if let Some(note) = self.0.iter_mut().find(|n| n.id == id) {
            note.x = x;
            note.y = y;
        }
    }

    pub(crate) fn recolour(&mut self, id: NoteId) {
        if let Some(note) = self.0.iter_mut().find(|n| n.id == id) {
            note.colour = match note.colour {
                GroupColour::Yellow => GroupColour::Blue,
                GroupColour::Blue => GroupColour::Purple,
                GroupColour::Purple => GroupColour::Green,
                GroupColour::Green | GroupColour::Red | GroupColour::Orange => GroupColour::Yellow,
            };
        }
    }

    pub(crate) fn remove(&mut self, id: NoteId) {
        self.0.retain(|note| note.id != id);
    }

    pub(crate) fn valid(&self) -> bool {
        let mut ids = HashSet::new();
        self.0.len() <= MAX_NOTES
            && self.0.iter().all(|note| {
                note.id.0 <= super::MAX_MODEL_ID
                    && ids.insert(note.id)
                    && note.text.len() <= MAX_TEXT
            })
    }

    pub(crate) fn corners(&self) -> impl Iterator<Item = Point> + '_ {
        self.0.iter().flat_map(Note::corners)
    }
}

impl Note {
    #[expect(
        clippy::cast_precision_loss,
        reason = "The map renders coordinates as f32; rounding very distant notes to the nearest representable map unit is acceptable"
    )]
    pub(crate) fn corners(&self) -> [Point; 2] {
        let x = self.x as f32;
        let y = self.y as f32;
        [
            Point { x, y },
            Point {
                x: x + f32::from(NOTE_WIDTH),
                y: y + f32::from(NOTE_HEIGHT),
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_links_do_not_change_content_or_placement_and_can_be_detached() {
        let mut notes = Notes::default();
        notes.add(10, 20);
        notes.add(30, 40);
        let first = notes.0[0].id;
        let second = notes.0[1].id;
        notes.edit(first, "Investigate storage");
        notes.link(first, Some(DeviceId(1)));
        notes.link(second, Some(DeviceId(2)));
        let network = crate::mock_data::network();
        assert!(notes.links_valid(&network));
        notes.move_to(first, -50, 60);
        notes.edit(first, "Storage checked");
        assert_eq!(notes.0[0].device, Some(DeviceId(1)));
        notes.detach(DeviceId(1));
        assert_eq!(notes.0[0].device, None);
        assert_eq!(notes.0[0].text, "Storage checked");
        assert_eq!((notes.0[0].x, notes.0[0].y), (-50, 60));
        assert_eq!(notes.0[1].device, Some(DeviceId(2)));
        notes.link(second, None);
        assert!(notes.0.iter().all(|note| note.device.is_none()));
        notes.link(second, Some(DeviceId(999_999)));
        assert!(!notes.links_valid(&network));
    }

    #[test]
    fn notes_can_be_edited_moved_coloured_and_removed_independently() {
        let mut notes = Notes::default();
        notes.add(10, 20);
        notes.add(30, 40);
        let id = notes.0[0].id;
        notes.edit(id, "First line\nSecond line");
        notes.move_to(id, -50, 60);
        notes.recolour(id);
        let note = &notes.0[0];
        assert_eq!(
            (note.text.as_str(), note.x, note.y, note.colour),
            ("First line\nSecond line", -50, 60, GroupColour::Blue)
        );
        notes.edit(id, &"x".repeat(MAX_TEXT + 1));
        assert!(
            !notes.valid(),
            "oversized text is kept so Save can report the limit"
        );
        notes.remove(id);
        assert_eq!(notes.0.len(), 1);
        assert_eq!(notes.0[0].text, "");
        assert!(notes.valid());
    }
}
