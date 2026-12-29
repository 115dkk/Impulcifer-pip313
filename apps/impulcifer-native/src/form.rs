//! The inputs of a page as state. They live as long as the page does, whatever
//! skin draws them and in whatever language, so a change of either loses
//! nothing that was typed.

use gpui_kit::component::IndexPath;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::searchable_list::SearchableListItem;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::*;

use crate::strings::t;

/// What an entry of a choice says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Say {
    /// A key of the catalogue.
    Key(&'static str),
    /// The same in every language: names, codes, numbers.
    Text(SharedString),
}

impl Say {
    pub fn text(&self, cx: &App) -> SharedString {
        match self {
            Self::Key(key) => t(cx, key),
            Self::Text(text) => text.clone(),
        }
    }
}

#[derive(Clone)]
pub struct Entry {
    value: SharedString,
    title: SharedString,
}

impl SearchableListItem for Entry {
    type Value = SharedString;
    fn title(&self) -> SharedString {
        self.title.clone()
    }
    fn value(&self) -> &SharedString {
        &self.value
    }
}

/// One of several values.
pub struct Choice {
    state: Entity<SelectState<Vec<Entry>>>,
    entries: Vec<(SharedString, Say)>,
}

impl Choice {
    pub fn new(
        entries: Vec<(SharedString, Say)>,
        chosen: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let titled = titled(&entries, cx);
        let at = place(&entries, chosen);
        Self {
            state: cx.new(|cx| SelectState::new(titled, Some(at), window, cx)),
            entries,
        }
    }

    pub fn value(&self, cx: &App) -> SharedString {
        self.state
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_default()
    }

    pub fn choose(&self, value: &str, window: &mut Window, cx: &mut App) {
        let at = place(&self.entries, value);
        self.state.update(cx, |state, cx| {
            state.set_selected_index(Some(at), window, cx)
        });
    }

    /// Other entries; the chosen value stays while it is still among them, and
    /// else the first one is chosen.
    pub fn offer(&mut self, entries: Vec<(SharedString, Say)>, window: &mut Window, cx: &mut App) {
        let chosen = self.value(cx);
        self.entries = entries;
        let titled = titled(&self.entries, cx);
        self.state
            .update(cx, |state, cx| state.set_items(titled, window, cx));
        self.choose(&chosen, window, cx);
    }

    /// The titles again, in the language of now.
    pub fn translate(&mut self, window: &mut Window, cx: &mut App) {
        self.offer(self.entries.clone(), window, cx);
    }

    /// Calls `then` when the person has chosen.
    pub fn on_choice<V: 'static>(
        &self,
        window: &Window,
        cx: &mut Context<V>,
        then: impl Fn(&mut V, SharedString, &mut Window, &mut Context<V>) + 'static,
    ) -> Subscription {
        cx.subscribe_in(
            &self.state,
            window,
            move |view, _, event: &SelectEvent<Vec<Entry>>, window, cx| {
                let SelectEvent::Confirm(value) = event;
                then(view, value.clone().unwrap_or_default(), window, cx);
                cx.notify();
            },
        )
    }

    pub fn select(&self, id: impl Into<ElementId>, label: SharedString) -> Select<Vec<Entry>> {
        Select::new(&self.state).id(id).accessibility_label(label)
    }
}

fn titled(entries: &[(SharedString, Say)], cx: &App) -> Vec<Entry> {
    entries
        .iter()
        .map(|(value, say)| Entry {
            value: value.clone(),
            title: say.text(cx),
        })
        .collect()
}

fn place(entries: &[(SharedString, Say)], value: &str) -> IndexPath {
    let at = entries.iter().position(|(known, _)| known == value);
    IndexPath::new(at.unwrap_or(0))
}

pub fn text_input(start: &str, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    let start = start.to_owned();
    cx.new(|cx| InputState::new(window, cx).default_value(start))
}

/// Writes into a field for the person. It counts as typed: the page hears of the
/// change (`set_value` of the Kit keeps it quiet) and it can be undone.
pub fn enter(
    state: &Entity<InputState>,
    text: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) {
    state.update(cx, |state, cx| state.replace_all(text, window, cx));
}

/// What is typed, without the space around it.
pub fn typed(state: &Entity<InputState>, cx: &App) -> String {
    state.read(cx).value().trim().to_owned()
}

/// Calls `then` on every change of the text.
pub fn on_typing<V: 'static>(
    state: &Entity<InputState>,
    window: &Window,
    cx: &mut Context<V>,
    then: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Subscription {
    cx.subscribe_in(
        state,
        window,
        move |view, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::Change) {
                then(view, window, cx);
                cx.notify();
            }
        },
    )
}

/// A number as people write it: `0,7` is one too.
pub fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    let text = if text.contains('.') {
        text.to_owned()
    } else {
        text.replace(',', ".")
    };
    text.parse().ok().filter(|number: &f64| number.is_finite())
}

/// The same for a field of whole numbers: what stands behind the point is
/// dropped, as the Tauri screen does.
pub fn whole(text: &str) -> Option<f64> {
    number(text).map(f64::trunc)
}
