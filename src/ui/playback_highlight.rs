//! Shared current-track highlight state for every track list.
//!
//! Lists register themselves with a weak reference so rows that are created
//! later (after scrolling or rebuilding a store) pick up the active highlight
//! through the row factory, while already-visible rows are refreshed in place
//! when the track or playback state changes.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use crate::models::{PlaybackState, Track};
use crate::ui::library_view::track_at_position;
use crate::ui::widgets;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HighlightKind {
    Playing,
    Paused,
}

impl HighlightKind {
    pub fn from_state(state: PlaybackState) -> Option<Self> {
        match state {
            PlaybackState::Playing | PlaybackState::Loading => Some(Self::Playing),
            PlaybackState::Paused => Some(Self::Paused),
            PlaybackState::Idle | PlaybackState::Stopped | PlaybackState::Error => None,
        }
    }

    fn css_class(self) -> &'static str {
        match self {
            Self::Playing => "hd-playing",
            Self::Paused => "hd-paused",
        }
    }

    fn icon_name(self) -> &'static str {
        match self {
            Self::Playing => "media-playback-start-symbolic",
            Self::Paused => "media-playback-pause-symbolic",
        }
    }

    fn accessible_suffix(self) -> &'static str {
        match self {
            Self::Playing => "currently playing",
            Self::Paused => "paused",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct HighlightSnapshot {
    track_id: Option<i64>,
    kind: Option<HighlightKind>,
}

#[derive(Clone, Default)]
pub struct PlaybackHighlight {
    snapshot: Rc<RefCell<HighlightSnapshot>>,
    lists: Rc<RefCell<Vec<glib::WeakRef<gtk::ListView>>>>,
}

impl PlaybackHighlight {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a track list for visible-row refreshes.
    pub fn register(&self, list: &gtk::ListView) {
        let snapshot = *self.snapshot.borrow();
        self.refresh_list(list, snapshot);
        let mut lists = self.lists.borrow_mut();
        lists.retain(|weak| weak.upgrade().is_some());
        lists.push(list.downgrade());
    }

    /// Updates the highlighted track and playback state. Unchanged updates are
    /// skipped so progress polling never churns row styles.
    pub fn update(&self, track_id: Option<i64>, state: PlaybackState) {
        let kind = HighlightKind::from_state(state);
        let next = HighlightSnapshot {
            track_id: track_id.filter(|_| kind.is_some()),
            kind,
        };
        if *self.snapshot.borrow() == next {
            return;
        }
        *self.snapshot.borrow_mut() = next;
        let lists: Vec<gtk::ListView> = self
            .lists
            .borrow()
            .iter()
            .filter_map(|weak| weak.upgrade())
            .collect();
        for list in lists {
            self.refresh_list(&list, next);
        }
    }

    /// Applies the active highlight to one freshly bound row.
    pub fn apply_row(&self, row: &gtk::Box, track: &Track) {
        let snapshot = *self.snapshot.borrow();
        let kind = if snapshot.track_id == Some(track.id) {
            snapshot.kind
        } else {
            None
        };
        apply_row_highlight(row, track, kind);
    }

    fn refresh_list(&self, list: &gtk::ListView, snapshot: HighlightSnapshot) {
        let mut stack = vec![list.clone().upcast::<gtk::Widget>()];
        while let Some(widget) = stack.pop() {
            if widget.has_css_class("track-row") {
                if let Ok(row) = widget.clone().downcast::<gtk::Box>() {
                    let position = row
                        .widget_name()
                        .strip_prefix("pos-")
                        .and_then(|value| value.parse::<u32>().ok());
                    if let Some(position) = position {
                        if let Some(track) = track_at_position(list, position) {
                            let kind = if snapshot.track_id == Some(track.id) {
                                snapshot.kind
                            } else {
                                None
                            };
                            apply_row_highlight(&row, &track, kind);
                        }
                    }
                }
            }
            let mut child = widget.first_child();
            while let Some(current) = child {
                stack.push(current.clone());
                child = current.next_sibling();
            }
        }
    }
}

fn apply_row_highlight(row: &gtk::Box, track: &Track, kind: Option<HighlightKind>) {
    row.remove_css_class(HighlightKind::Playing.css_class());
    row.remove_css_class(HighlightKind::Paused.css_class());
    if let Some(kind) = kind {
        row.add_css_class(kind.css_class());
    }
    if let Some(indicator) = widgets::find_named::<gtk::Image>(row, "playing-indicator") {
        match kind {
            Some(kind) => {
                indicator.set_icon_name(Some(kind.icon_name()));
                indicator.set_opacity(1.0);
            }
            None => {
                indicator.set_icon_name(Some(HighlightKind::Playing.icon_name()));
                indicator.set_opacity(0.0);
            }
        }
    }
    let base = format!(
        "{} by {} from {}",
        track.display_title(),
        track.display_artist(),
        track.display_album()
    );
    let label = match kind {
        Some(kind) => format!("{base} — {}", kind.accessible_suffix()),
        None => base,
    };
    widgets::set_accessible(row, &label, Some(&track.path));
}
