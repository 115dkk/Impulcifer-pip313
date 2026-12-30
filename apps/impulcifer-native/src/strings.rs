//! The catalogue of the chosen language. The screen holds no text of its own: a
//! key that is missing shows as the key, and `tests::catalogue` finds it.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::{App, Global, SharedString};

pub type Words = HashMap<String, SharedString>;

pub struct Strings(pub Arc<Words>);

impl Global for Strings {}

pub fn t(cx: &App, key: &str) -> SharedString {
    let words = &cx.global::<Strings>().0;
    words
        .get(key)
        .cloned()
        .unwrap_or_else(|| key.to_owned().into())
}

/// The text of `key` with its placeholders filled.
pub fn tf(cx: &App, key: &str, values: &[(&str, &str)]) -> SharedString {
    fill(&t(cx, key), values).into()
}

/// The facts of a text that puts a middle dot between them, each filled. A value
/// may hold such a dot itself, so the text is taken apart first.
pub fn parts(cx: &App, key: &str, values: &[(&str, &str)]) -> Vec<SharedString> {
    let text = t(cx, key);
    let parts = text.split(" · ");
    parts.map(|part| fill(part, values).into()).collect()
}

/// The text of a label that stands beside its control: the catalogue's labels
/// end in a colon, made for a form where the field follows on the line.
pub fn label(cx: &App, key: &str) -> SharedString {
    let text = t(cx, key);
    let plain = text.trim_end_matches([':', '：', ' ', '\u{a0}', '\u{202f}']);
    if plain.len() == text.len() {
        text
    } else {
        plain.to_owned().into()
    }
}

/// [`label`] for a field that shows its unit itself: the name without the unit in
/// brackets at its end, and that unit.
pub fn label_and_unit(cx: &App, key: &str) -> (SharedString, Option<SharedString>) {
    let text = label(cx, key);
    match apart(&text) {
        Some((name, unit)) => (name.to_owned().into(), Some(unit.to_owned().into())),
        None => (text, None),
    }
}

fn apart(text: &str) -> Option<(&str, &str)> {
    let inside = text.strip_suffix([')', '）'])?;
    let (name, unit) = inside.rsplit_once(['(', '（'])?;
    Some((name.trim_end(), unit))
}

fn fill(text: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let value = rest.find('}').and_then(|end| {
            let name = &rest[1..end];
            let (_, value) = values.iter().find(|(known, _)| *known == name)?;
            Some((end, *value))
        });
        match value {
            Some((end, value)) => {
                out.push_str(value);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_value_with_braces_is_not_filled_again() {
        let filled = super::fill("{a} → {b} {c", &[("a", "{b}"), ("b", "2")]);
        assert_eq!(filled, "{b} → 2 {c");
    }

    #[test]
    fn a_unit_is_taken_from_the_end_of_a_label() {
        let volume = super::apart("Объём комнаты (м³)");
        assert_eq!(volume, Some(("Объём комнаты", "м³")));
        assert_eq!(super::apart("头部半径（cm）"), Some(("头部半径", "cm")));
        assert_eq!(super::apart("Tilt"), None);
    }
}
