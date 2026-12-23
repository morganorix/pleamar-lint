//! The blocks of a Luau file: what each name is bound to where it is read, and the functions.

use crate::model::rules::luau_code::{LuauCode, is_name};
use std::collections::{BTreeMap, BTreeSet};

/// The words after which an `if` starts an expression, which no `end` closes.
const BEFORE_VALUE: &[&str] = &[
    "=", "+=", "-=", "*=", "/=", "//=", "%=", "^=", "..=", "(", "[", "{", ",", "return", "..", "and", "or", "not",
    "==", "~=", "<", "<=", ">=", "+", "-", "*", "/", "//", "%", "^", "in", "while", "until", "if", "elseif",
];

/// What a name is bound to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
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
pub(super) struct Function<'text> {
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

/// A block, or an `if` that waits for its `then` or its `else`.
#[derive(Debug)]
enum Open {
    Block { bindings: Vec<usize>, function: Option<usize> },
    If { is_value: bool },
}

/// See the module documentation.
#[derive(Debug, Default)]
pub(super) struct Blocks<'text> {
    /// Whether the blocks of the file close as expected; nothing is known of the others.
    pub is_whole: bool,
    pub functions: Vec<Function<'text>>,
    bindings: Vec<Binding<'text>>,
    /// The positions of the `do` of the `for` and `while`.
    pub loop_words: BTreeSet<usize>,
    /// The number of each function, by the position of its `function`.
    numbers: BTreeMap<usize, usize>,
}

impl<'text> Blocks<'text> {
    /// Reads `code`; nothing is known of a file whose blocks do not close as expected.
    pub(super) fn read(code: &LuauCode<'text>) -> Self {
        let mut blocks = Self::default();
        if blocks.fill(code).is_some() { Self { is_whole: true, ..blocks } } else { Self::default() }
    }

    fn fill(&mut self, code: &LuauCode<'text>) -> Option<()> {
        let mut open = vec![Open::Block { bindings: Vec::new(), function: None }];
        // The `for` and `while` that wait for their `do`: how many blocks were open, and their position.
        let mut loops: Vec<(usize, usize)> = Vec::new();
        let mut is_value = false;
        for index in 0..code.count() {
            match code.text(index) {
                "local" if code.text(index + 1) == "function" => {
                    self.bind(&mut open, code.text(index + 2), index, Origin::Other)?;
                }
                "local" => {
                    let mut names = Vec::new();
                    code.bound_list(index + 1, &mut names);
                    // The first value of names without a type; the others are not followed.
                    let equals = index + 2 * names.len();
                    let is_simple = !names.is_empty() && code.text(equals) == "=";
                    for (rank, name) in names.into_iter().enumerate() {
                        let is_first = is_simple && rank == 0;
                        let origin = if is_first { Origin::Value(equals + 1) } else { Origin::Other };
                        self.bind(&mut open, name, index, origin)?;
                    }
                }
                "function" => self.open_function(code, index, &mut open)?,
                "for" | "while" => loops.push((open.len(), index)),
                "do" => {
                    let start = loops.pop_if(|(count, _)| *count == open.len()).map(|(_, start)| start);
                    open.push(Open::Block { bindings: Vec::new(), function: None });
                    if let Some(start) = start {
                        self.loop_words.insert(index);
                        if code.text(start) == "for" {
                            self.bind_loop(code, start, index, &mut open)?;
                        }
                    }
                }
                "repeat" => open.push(Open::Block { bindings: Vec::new(), function: None }),
                "if" => {
                    let before = code.before(index);
                    let is_compared = before == ">" && index > 0 && code.line(index) == code.line(index - 1);
                    let is_nested = matches!(before, "then" | "else") && is_value;
                    let is_value = BEFORE_VALUE.contains(&before) || is_compared || is_nested;
                    open.push(Open::If { is_value });
                }
                "then" => {
                    let Some(Open::If { is_value: kind }) = open.last() else { return None };
                    is_value = *kind;
                    if !is_value {
                        open.pop();
                        open.push(Open::Block { bindings: Vec::new(), function: None });
                    }
                }
                "else" | "elseif" => {
                    is_value = matches!(open.last()?, Open::If { .. });
                    let is_last = code.text(index) == "else";
                    if !is_value {
                        self.close(open.pop()?, index)?;
                        open.push(if is_last {
                            Open::Block { bindings: Vec::new(), function: None }
                        } else {
                            Open::If { is_value: false }
                        });
                    } else if is_last {
                        open.pop();
                    }
                }
                "end" | "until" => self.close(open.pop()?, index)?,
                _ => {}
            }
        }
        self.close(open.pop()?, code.count())?;
        open.is_empty().then_some(())
    }

    /// Binds `name` from the word `from` to the end of the last block of `open`.
    fn bind(&mut self, open: &mut [Open], name: &'text str, from: usize, origin: Origin) -> Option<()> {
        let Some(Open::Block { bindings, .. }) = open.last_mut() else { return None };
        bindings.push(self.bindings.len());
        self.bindings.push(Binding { name, from, to: from, origin });
        Some(())
    }

    /// Binds the names of the `for` at `start`, whose `do` is at `index`.
    fn bind_loop(&mut self, code: &LuauCode<'text>, start: usize, index: usize, open: &mut [Open]) -> Option<()> {
        let mut names = Vec::new();
        code.bound_list(start + 1, &mut names);
        let after = |mark: &str| (start..index).find(|&word| code.text(word) == mark).map(|word| word + 1);
        let (list, bounds) = (after("in"), after("="));
        for (rank, name) in names.into_iter().enumerate() {
            let origin = match (rank, list, bounds) {
                (0, Some(from), _) => Origin::Key(from, index),
                (1, Some(from), _) => Origin::Element(from, index),
                (0, None, Some(from)) => Origin::Count(from, index),
                _ => Origin::Other,
            };
            self.bind(open, name, index, origin)?;
        }
        Some(())
    }

    fn close(&mut self, block: Open, end: usize) -> Option<()> {
        let Open::Block { bindings, function } = block else { return None };
        for number in bindings {
            self.bindings.get_mut(number)?.to = end;
        }
        if let Some(number) = function {
            self.functions.get_mut(number)?.end = end;
        }
        Some(())
    }

    fn open_function(&mut self, code: &LuauCode<'text>, index: usize, open: &mut Vec<Open>) -> Option<()> {
        let number = self.functions.len();
        let mut function = Function { name: None, word: index, is_local: false, is_method: false, end: index };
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
        self.numbers.insert(index, number);
        self.functions.push(function);
        open.push(Open::Block { bindings: Vec::new(), function: Some(number) });
        let mut names = Vec::new();
        code.parameters(index + 1, &mut names);
        for (position, name) in names.into_iter().enumerate() {
            self.bind(open, name, index, Origin::Parameter { function: number, position })?;
        }
        Some(())
    }

    /// The position of the `end` of the function whose `function` is at `index`.
    pub(super) fn end_of_function(&self, index: usize) -> Option<usize> {
        Some(self.functions.get(*self.numbers.get(&index)?)?.end)
    }

    /// The word from which the name read at `index` is bound: its `function` for a parameter.
    pub(super) fn bound_at(&self, code: &LuauCode<'text>, index: usize) -> Option<usize> {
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
    pub(super) fn origin(&self, code: &LuauCode<'text>, index: usize) -> Option<Origin> {
        self.origin_of(code, code.text(index), index)
    }

    /// The same for `name`, read inside the text at `index`.
    pub(super) fn origin_of(&self, code: &LuauCode<'text>, name: &str, index: usize) -> Option<Origin> {
        let binding = self.binding_of(name, index)?;
        // The key of a table looks like a write: the name is then left unknown, which is only a doubt more.
        let is_again = |index: usize| code.before(index) != "local" && code.is_written(index, index + 1);
        let is_kept = !self.uses(code, binding).any(is_again);
        is_kept.then_some(binding.origin)
    }

    /// The fields read from the name at `index` wherever it is the same one.
    pub(super) fn fields_read(&self, code: &LuauCode<'text>, index: usize) -> BTreeSet<&'text str> {
        let Some(binding) = self.binding(code, index) else { return BTreeSet::new() };
        let read = self.uses(code, binding).filter(|&index| code.text(index + 1) == "." && code.text(index + 3) != "(");
        read.map(|index| code.text(index + 2)).collect()
    }
}
