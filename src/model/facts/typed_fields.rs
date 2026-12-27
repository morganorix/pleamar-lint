//! The fields that a person types in, and where the logic reads what was typed.

use crate::core::plm::tree::{Shape, Tree};
use crate::core::plm::{Token, name_of, written};
use crate::model::facts::engine_calls::{Called, only_text};
use crate::model::facts::luau_blocks::Origin;
use crate::model::facts::luau_code::content;
use crate::model::facts::luau_project::{Place, Project};
use std::collections::BTreeSet;
use std::ops::Range;

/// The event of a field that is sent, before its name (`src/logic_luau.rs` of pleamar 0.9.0-exp.17).
const SENT: &str = "submit:";

/// How many names are followed from an expression to what gives it its value.
const DEEPEST: usize = 4;

/// An element of a scene and what its own block says.
pub(in crate::model) struct Marked<'tree, 'text> {
    tree: &'tree Tree<'text>,
    /// The words of its header.
    head: Range<usize>,
    /// Its position among the entries of the scene.
    at: usize,
}

/// Every element of a scene.
pub(in crate::model) fn elements<'tree, 'text>(tree: &'tree Tree<'text>) -> impl Iterator<Item = Marked<'tree, 'text>> {
    tree.entries.iter().enumerate().filter_map(move |(at, entry)| match &entry.shape {
        Shape::Element { head, .. } => Some(Marked { tree, head: head.clone(), at }),
        Shape::Property { .. } => None,
    })
}

impl<'tree> Marked<'tree, '_> {
    /// The names of its header: `zone box close` gives the three.
    pub(in crate::model) fn words(&self) -> impl Iterator<Item = &'tree str> {
        self.tree.words.get(self.head.clone()).unwrap_or_default().iter().map_while(|word| name_of(Some(word)))
    }

    /// The name of a field; nothing for another element.
    pub(in crate::model) fn field(&self) -> Option<&'tree str> {
        let mut words = self.words();
        (words.next()? == "input").then(|| words.next())?
    }

    /// The words from its header to the end of its block.
    pub(in crate::model) fn inside(&self) -> &'tree [Token] {
        let close = match self.tree.entries.get(self.at).map(|entry| &entry.shape) {
            Some(Shape::Element { close: Some(close), .. }) => *close,
            _ => self.head.end,
        };
        self.tree.words.get(self.head.start..close).unwrap_or_default()
    }

    pub(in crate::model) fn line(&self) -> usize {
        self.tree.words.get(self.head.start).map_or(1, |word| word.line)
    }

    /// The words of the property `name`.
    pub(in crate::model) fn property(&self, name: &str) -> Option<Range<usize>> {
        // What its block holds comes right after it.
        let inside = self.tree.entries.iter().skip(self.at + 1).take_while(|entry| entry.parent >= Some(self.at));
        inside.into_iter().find_map(|entry| match &entry.shape {
            Shape::Property { name: at, value } if entry.parent == Some(self.at) => {
                (name_of(self.tree.words.get(*at)) == Some(name)).then(|| value.clone())
            }
            _ => None,
        })
    }

    /// The words that are the value of the property `name`.
    pub(in crate::model) fn value(&self, name: &str) -> Option<&'tree [Token]> {
        self.tree.words.get(self.property(name)?)
    }

    /// The elements that hold it, the nearest first.
    pub(in crate::model) fn around(&self) -> impl Iterator<Item = Self> {
        let parent = |at: usize| self.tree.entries.get(at)?.parent;
        std::iter::successors(parent(self.at), move |&at| parent(at)).filter_map(|at| {
            match &self.tree.entries.get(at)?.shape {
                Shape::Element { head, .. } => Some(Marked { tree: self.tree, head: head.clone(), at }),
                Shape::Property { .. } => None,
            }
        })
    }

    /// The elements that it holds, at any depth.
    pub(in crate::model) fn held(&self) -> impl Iterator<Item = Self> {
        let (tree, at) = (self.tree, self.at);
        let inside =
            tree.entries.iter().enumerate().skip(at + 1).take_while(move |(_, entry)| entry.parent >= Some(at));
        inside.filter_map(move |(at, entry)| match &entry.shape {
            Shape::Element { head, .. } => Some(Marked { tree, head: head.clone(), at }),
            Shape::Property { .. } => None,
        })
    }

    /// Whether `other` is the same element.
    pub(in crate::model) fn is(&self, other: &Self) -> bool {
        std::ptr::eq(self.tree, other.tree) && self.at == other.at
    }

    /// Its header.
    pub(in crate::model) fn header(&self) -> &'tree [Token] {
        self.tree.words.get(self.head.clone()).unwrap_or_default()
    }

    /// The names of its own properties, those of a `model` being its fields.
    pub(in crate::model) fn properties(&self) -> impl Iterator<Item = &'tree str> {
        let inside = self.tree.entries.iter().skip(self.at + 1).take_while(|entry| entry.parent >= Some(self.at));
        inside.into_iter().filter(|entry| entry.parent == Some(self.at)).filter_map(|entry| match &entry.shape {
            Shape::Property { name, .. } => name_of(self.tree.words.get(*name)),
            Shape::Element { .. } => None,
        })
    }

    /// The word that is the whole value of the property `name`.
    pub(in crate::model) fn word(&self, name: &str) -> Option<&'tree str> {
        let value = self.property(name)?;
        (value.len() == 1).then(|| name_of(self.tree.words.get(value.start)))?
    }

    /// The text that starts the value of the property `name`.
    pub(in crate::model) fn text(&self, name: &str) -> Option<&'tree str> {
        written(self.tree.words.get(self.property(name)?.start))
    }

    /// Whether what is typed in it is hidden, always or at times.
    pub(in crate::model) fn is_secret(&self) -> bool {
        self.property("secret").is_some() && self.word("secret") != Some("false")
    }
}

/// The functions that the logic gives to `on`, by the event that calls them.
pub(in crate::model) fn handlers(project: &Project<'_, '_>, calls: &[Called]) -> Vec<(String, Place)> {
    let given = calls.iter().filter(|call| call.function == "on").filter_map(|call| match call.items.as_slice() {
        [event, function, ..] => Some((only_text(project, *event)?, *function)),
        _ => None,
    });
    given.collect()
}

/// The fields whose text the expression at `place` holds, `handlers` being those of the logic.
pub(in crate::model) fn typed_in(
    project: &Project<'_, '_>,
    handlers: &[(String, Place)],
    place: Place,
) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    gather(project, handlers, place, DEEPEST, &mut found);
    found
}

fn gather(
    project: &Project<'_, '_>,
    handlers: &[(String, Place)],
    place: Place,
    left: usize,
    found: &mut BTreeSet<String>,
) {
    let (Some(code), Some(blocks)) = (project.code(place.file), project.blocks(place.file)) else { return };
    // What is compared or counted is not the text itself.
    if (place.from..place.to).any(|index| matches!(code.text(index), "==" | "~=" | "#" | "function")) {
        return;
    }
    for index in (place.from..place.to).filter(|&index| !code.is_field(index) && !code.is_key(index)) {
        if code.text(index) == "text" && blocks.bound_at(code, index).is_none() {
            let name = match code.text(index + 1) {
                "." => Some(code.text(index + 2)),
                "[" => content(code.text(index + 2)),
                _ => None,
            };
            found.extend(name.map(str::to_owned));
            continue;
        }
        match blocks.origin(code, index) {
            Some(Origin::Parameter { function, position: 0 }) => {
                let Some(function) = blocks.functions.get(function) else { continue };
                let is_it = |given: &Place| {
                    given.file == place.file
                        && blocks.function_at(given.from).is_some_and(|one| one.closing == function.closing)
                };
                let events = handlers.iter().filter(|(_, given)| is_it(given));
                found.extend(events.filter_map(|(event, _)| event.strip_prefix(SENT)).map(str::to_owned));
            }
            Some(Origin::Value(from)) if left > 0 => {
                if let Some(value) = project.expression(place.file, from) {
                    gather(project, handlers, value, left - 1, found);
                }
            }
            _ => {}
        }
    }
}
