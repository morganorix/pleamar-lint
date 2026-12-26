//! The blocks of a Luau file: what each name is bound to where it is read, and the functions.

use crate::core::luau::tree::{Origin as Read, Tree};
use crate::model::facts::luau_code::{LuauCode, is_name};
use std::collections::{BTreeMap, BTreeSet};

/// What a name is bound to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::model) enum Origin {
    /// `local name = …`: where the value starts.
    Value(usize),
    /// The second name of `for _, name in list`: the words of the list.
    Element(usize, usize),
    /// The first name of `for name in list`: the words of the list.
    Key(usize, usize),
    /// The name of `for name = 1, 8`: the words of the two bounds.
    Count(usize, usize),
    /// A parameter of a function, by its number in the file.
    Parameter { function: usize, position: usize },
    /// Anything else.
    Other,
}

/// A name, and the words where it can be read.
#[derive(Debug)]
struct Binding<'text> {
    name: &'text str,
    from: usize,
    to: usize,
    origin: Origin,
}

/// A function of a file.
#[derive(Debug)]
pub(in crate::model) struct Function<'text> {
    /// Its name, or that of the field that holds it; nothing for one given as a value.
    pub name: Option<&'text str>,
    /// The position of the name.
    pub word: usize,
    /// Whether it is called by its name alone.
    pub is_local: bool,
    /// Whether it is written `Class:name`, without its `self`.
    pub is_method: bool,
    /// The position of its last word, its `end`.
    pub end: usize,
}

/// See the module documentation.
#[derive(Debug, Default)]
pub(in crate::model) struct Blocks<'text> {
    /// Whether the whole file was read; nothing is known of the others.
    pub is_whole: bool,
    pub functions: Vec<Function<'text>>,
    bindings: Vec<Binding<'text>>,
    /// The positions of the `do` of the `for` and `while`.
    pub loop_words: BTreeSet<usize>,
    /// The number of each function, by the position of its `function`.
    numbers: BTreeMap<usize, usize>,
}

impl<'text> Blocks<'text> {
    /// Reads the tree of `code`: what could be read of a file that was not read whole.
    pub(in crate::model) fn read(code: &LuauCode<'text>, tree: &Tree) -> Self {
        let mut blocks = Self { is_whole: tree.errors().is_empty(), ..Self::default() };
        let outline = tree.outline();
        // The functions written in an interpolated text are no words of the code.
        let mut numbers = Vec::new();
        for &(keyword, end) in &outline.functions {
            let words = code.word_at(keyword).zip(code.word_at(end));
            numbers.push(words.map(|_| blocks.functions.len()));
            if let Some((keyword, end)) = words {
                blocks.numbers.insert(keyword, blocks.functions.len());
                blocks.functions.push(function_at(code, keyword, end));
            }
        }
        for bound in &outline.bindings {
            let both = |at, body| code.word_at(at).zip(code.word_at(body));
            let origin = match bound.origin {
                Read::Value(at) => code.word_at(at).map(Origin::Value),
                Read::Element(at, body) => both(at, body).map(|(list, end)| Origin::Element(list, end)),
                Read::Key(at, body) => both(at, body).map(|(list, end)| Origin::Key(list, end)),
                Read::Count(at, body) => both(at, body).map(|(first, end)| Origin::Count(first, end)),
                Read::Parameter { function, position } => {
                    let function = numbers.get(function).copied().flatten();
                    function.map(|function| Origin::Parameter { function, position })
                }
                Read::Other => Some(Origin::Other),
            };
            let Some(from) = code.word_at(bound.from) else { continue };
            let to = code.words_before(bound.to);
            let Some(name) = code.word_at(bound.name).map(|word| code.text(word)) else { continue };
            blocks.bindings.push(Binding { name, from, to, origin: origin.unwrap_or(Origin::Other) });
        }
        blocks.loop_words = outline.loop_words.iter().filter_map(|&at| code.word_at(at)).collect();
        blocks
    }

    /// The position of the `end` of the function whose `function` is at `index`.
    pub(in crate::model) fn end_of_function(&self, index: usize) -> Option<usize> {
        Some(self.functions.get(*self.numbers.get(&index)?)?.end)
    }

    /// The word from which the name read at `index` is bound: its `function` for a parameter.
    pub(in crate::model) fn bound_at(&self, code: &LuauCode<'text>, index: usize) -> Option<usize> {
        Some(self.binding(code, index)?.from)
    }

    /// The binding of the name read at `index`.
    fn binding(&self, code: &LuauCode<'text>, index: usize) -> Option<&Binding<'text>> {
        self.binding_of(code.text(index), index)
    }

    /// The binding of `name` where the word at `index` is.
    fn binding_of(&self, name: &str, index: usize) -> Option<&Binding<'text>> {
        // They are read in the order of the file: the last one hides the others.
        self.bindings.iter().rfind(|one| one.name == name && one.from < index && index < one.to)
    }

    /// The positions where the name bound by `binding` is used.
    fn uses(&self, code: &LuauCode<'text>, binding: &Binding<'text>) -> impl Iterator<Item = usize> {
        (binding.from..binding.to).filter(move |&index| {
            code.text(index) == binding.name
                && !code.is_field(index)
                && self.binding(code, index).is_some_and(|one| one.from == binding.from)
        })
    }

    /// What the name at `index` is bound to; nothing when it is bound elsewhere or written again.
    pub(in crate::model) fn origin(&self, code: &LuauCode<'text>, index: usize) -> Option<Origin> {
        self.origin_of(code, code.text(index), index)
    }

    /// The same for `name`, read inside the text at `index`.
    pub(in crate::model) fn origin_of(&self, code: &LuauCode<'text>, name: &str, index: usize) -> Option<Origin> {
        let binding = self.binding_of(name, index)?;
        // The key of a table looks like a write: the name is then left unknown, which is only a doubt more.
        let is_again = |index: usize| code.before(index) != "local" && code.is_written(index, index + 1);
        let is_kept = !self.uses(code, binding).any(is_again);
        is_kept.then_some(binding.origin)
    }

    /// The fields read from the name at `index` wherever it is the same one.
    pub(in crate::model) fn fields_read(&self, code: &LuauCode<'text>, index: usize) -> BTreeSet<&'text str> {
        let Some(binding) = self.binding(code, index) else { return BTreeSet::new() };
        let read = self.uses(code, binding).filter(|&index| code.text(index + 1) == "." && code.text(index + 3) != "(");
        read.map(|index| code.text(index + 2)).collect()
    }
}

/// The function whose `function` is the word `index` and whose `end` is the word `end`, named as written.
fn function_at<'text>(code: &LuauCode<'text>, index: usize, end: usize) -> Function<'text> {
    let mut function = Function { name: None, word: index, is_local: false, is_method: false, end };
    if is_name(code.text(index + 1)) {
        let mut word = index + 1;
        while matches!(code.text(word + 1), "." | ":") {
            word += 2;
        }
        function.name = Some(code.text(word));
        function.word = word;
        function.is_local = !code.is_field(word);
        function.is_method = code.before(word) == ":";
    } else if code.before(index) == "="
        && let Some(word) = index.checked_sub(2).filter(|&word| is_name(code.text(word)))
    {
        function.is_local = code.before(word) == "local";
        let is_held = function.is_local || matches!(code.before(word), "." | "{" | "," | ";");
        function.name = is_held.then(|| code.text(word));
        function.word = word;
    }
    function
}
