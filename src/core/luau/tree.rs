//! The tree of a Luau file, read by the `full_moon` library. No other file of `src/` names it, and
//! nothing of it goes out of here: replacing the library touches this file only.
//!
//! A byte order mark is taken off before the reading; lines keep their numbers.
//!
//! A file that is not well written gives a partial tree and [`Tree::faults`], which are no findings.
//! The library also gives up past about 60 things nested in one another (`"x" .. "x" .. …`, or blocks)
//! and says so in the errors: it does not crash. Either way [`Tree::blocks`] is empty, since a partial
//! tree would tell wrong lengths and levels: nothing is said of the blocks of such a file, a long
//! chain far from any function included. [`Tree::lines`] is read from the words of the whole file, so
//! it does not depend on the errors.

use super::fault::{end_of, explained};
use super::starts_name;
use crate::core::fault::Fault;
use full_moon::ast::punctuated::Punctuated;
use full_moon::ast::{self, CompoundAssignment, luau};
use full_moon::node::Node;
use full_moon::tokenizer::{Lexer, LexerResult, Symbol, Token, TokenReference, TokenType};
use full_moon::visitors::Visitor;
use full_moon::{LuaVersion, parse_fallible};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Display;

/// The stack a file is read on. The library recurses up to its own limit, which takes more than the
/// 2 MiB of an ordinary thread.
const STACK: usize = 16 << 20;

/// The place of a word that the library made up to go on after a mistake, such as a missing `end`:
/// past any text, so that the block it closes goes on to the end of the file.
const NOWHERE: usize = !0;

/// The outermost function around a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outermost {
    /// The block is in no function.
    TopLevel,
    /// A function given as an argument or returned.
    Anonymous,
    /// Its name.
    Named(String),
}

/// A `function`, `if`, `for`, `while`, `repeat` or `do`. An `if` expression is no block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// Line of the word that opens it.
    pub line: usize,
    /// Line of its `end` or `until`.
    pub end_line: usize,
    /// Name of a function that has one, or is stored in a name, a field or a key.
    pub function_name: Option<String>,
    /// Number of blocks open in the outermost function once this one is, the outermost function
    /// not counted; outside any function, the number of open blocks.
    pub level: usize,
    /// The outermost function the block is in, or is.
    pub outermost: Outermost,
}

/// A write to a bare name that starts its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Write {
    /// `name = value`, with something after the `=` on the line.
    Variable(String),
    /// `function name(`.
    Function(String),
}

/// What a line holds that concerns the names shared by all files.
///
/// The top level of a file is told by the margin: what starts its line is taken as written there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    /// The write that starts the line.
    pub write: Option<Write>,
    /// The names that a `local` or `const` starting the line declares on it.
    pub declared: Vec<String>,
    /// Whether `_G` is used, in an interpolated string too.
    pub uses_global_table: bool,
}

/// Where the value that a name is bound to comes from. Places are bytes of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// `local name = …`, the first name, without a type: where the value starts.
    Value(usize),
    /// The second name of a generic `for`: where its list starts, and its `do`.
    Element(usize, usize),
    /// The first name of a generic `for`: the same.
    Key(usize, usize),
    /// The name of a numeric `for`: where its first bound starts, and its `do`.
    Count(usize, usize),
    /// A parameter, by the number of its function in [`Outline::functions`].
    Parameter { function: usize, position: usize },
    /// Anything else.
    Other,
}

/// A name, and the bytes between which it can be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// Where the name is written.
    pub name: usize,
    pub from: usize,
    /// The word that closes its block; past the text at the top level.
    pub to: usize,
    pub origin: Origin,
}

/// The bytes where the first and the last word of a piece of code start.
pub type Span = (usize, usize);

/// A `function`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub keyword: usize,
    /// The names of its parameters, `...` left out.
    pub parameters: Vec<usize>,
    /// The `)` that closes its parameters.
    pub closing: usize,
    /// Its `end`; past the text when it is missing.
    pub end: usize,
}

/// A `local` or `const` that declares names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub keyword: usize,
    pub names: Vec<usize>,
    /// From the first word of the first value to the last word of the last one.
    pub values: Option<Span>,
}

/// `a, b = 1, 2` or `a += 1`.
///
/// A target is a path when it is a name followed by nothing but fields and indexes: `a`, `a.b[1]`,
/// not `f().a`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    /// The bounds of each target, nothing for one that is no path.
    pub targets: Vec<Option<Span>>,
    pub values: Vec<Span>,
    /// `a += b`: the value is worked out from the target.
    pub is_compound: bool,
}

/// `a == b` or `a ~= b`, where the left side is a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    pub left: Span,
    pub right: Span,
}

/// The pieces of a file, told by the bytes of the text where their words start.
#[derive(Debug, Clone, Default)]
pub struct Outline {
    /// In the order they open.
    pub functions: Vec<Function>,
    /// The names, in the order they are declared.
    pub bindings: Vec<Binding>,
    pub declarations: Vec<Declaration>,
    pub assignments: Vec<Assignment>,
    pub comparisons: Vec<Comparison>,
    /// Each name of a path, and the name that starts the path.
    pub path_names: Vec<(usize, usize)>,
    /// The names whose content a target writes: `a` and `c` in `a[1].c[2] = 3`.
    pub filled: Vec<usize>,
    /// The `name` of each `{ name = … }`.
    pub keys: Vec<usize>,
    /// The `do` of each `for` and `while`.
    pub loop_words: Vec<usize>,
    /// The `then` of each `elseif` that is no expression.
    pub else_if_words: Vec<usize>,
}

/// A Luau file, read.
#[derive(Debug, Clone, Default)]
pub struct Tree {
    faults: Vec<Fault>,
    blocks: Vec<Block>,
    lines: BTreeMap<usize, Line>,
    outline: Outline,
}

impl Tree {
    /// Reads `text`; it never fails.
    #[must_use]
    pub fn read(text: &str) -> Self {
        std::thread::scope(|scope| {
            let reader = std::thread::Builder::new().stack_size(STACK);
            match reader.spawn_scoped(scope, || Self::read_on_this_stack(text)) {
                Ok(handle) => handle.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
                Err(error) => {
                    let what = format!("no thread to read the file: {error}");
                    Self { faults: vec![Fault { line: 1, column: 1, what }], ..Self::default() }
                }
            }
        })
    }

    fn read_on_this_stack(text: &str) -> Self {
        let code = text.strip_prefix('\u{feff}').unwrap_or(text);
        let parsed = parse_fallible(code, LuaVersion::luau());
        let end = end_of(code);
        let mut faults: Vec<Fault> = parsed.errors().iter().map(|error| fault_of(error, end)).collect();
        faults.sort_by_key(|fault| (fault.line, fault.column));
        let mut reader = BlockReader::default();
        if faults.is_empty() {
            reader.visit_ast(parsed.ast());
        }
        let first = parsed.ast().tokens().next();
        let mut outline = OutlineReader { shift: text.len() - code.len(), first, ..OutlineReader::default() };
        outline.visit_ast(parsed.ast());
        let outline = outline.finish();
        Self { faults, blocks: reader.blocks, lines: lines(code, code.len() != text.len()), outline }
    }

    /// Why the tree is partial, in the order of the text; empty when the whole file was read.
    #[must_use]
    pub fn faults(&self) -> &[Fault] {
        &self.faults
    }

    /// The blocks, in the order they open; none when there are faults.
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// The bounds of its pieces; only what could be read when there are faults.
    #[must_use]
    pub fn outline(&self) -> &Outline {
        &self.outline
    }

    /// The lines that write, declare or use `_G`, by number.
    #[must_use]
    pub fn lines(&self) -> &BTreeMap<usize, Line> {
        &self.lines
    }
}

/// A block still open where the reading is.
#[derive(Debug)]
struct Open {
    /// Its place in the blocks.
    index: usize,
    /// Byte of its `end` or `until`.
    end: usize,
    is_function: bool,
}

/// Collects the blocks as the tree is walked, in the order of the source.
#[derive(Default)]
struct BlockReader {
    blocks: Vec<Block>,
    open: Vec<Open>,
    /// The names of the function values, by the byte of their `function`.
    stored_names: HashMap<usize, String>,
}

/// What opens a block.
enum Kind {
    Function(Option<String>),
    Other,
}

fn byte(token: &TokenReference) -> usize {
    token.token().start_position().bytes()
}

fn line(token: &TokenReference) -> usize {
    token.token().start_position().line()
}

/// The words of `node` in the order they are written, without spaces and comments. They are read from
/// its text, since the library does not give the two brackets of a pair at their places.
fn words(node: &impl Display) -> Vec<String> {
    significant(&node.to_string()).iter().map(ToString::to_string).collect()
}

/// The name, field or key that ends `variable` (`a.b["c"]`).
fn target_name(variable: &[String]) -> String {
    let at = |index: usize| variable.get(index).map_or("", String::as_str);
    let mut start = variable.len();
    while let Some(last) = start.checked_sub(1) {
        if at(last) == "]" {
            let mut depth = 0_usize;
            let opening = variable.get(..=last).unwrap_or_default().iter().rposition(|word| {
                match word.as_str() {
                    "]" => depth += 1,
                    "[" => depth = depth.saturating_sub(1),
                    _ => {}
                }
                depth == 0
            });
            start = opening.unwrap_or(0);
            continue;
        }
        if !starts_name(at(last)) {
            break;
        }
        start = last;
        match start.checked_sub(1) {
            Some(dot) if at(dot) == "." => start = dot,
            _ => break,
        }
    }
    variable.get(start..).unwrap_or_default().concat()
}

impl BlockReader {
    /// Adds the block that goes from `opening` to `closing`.
    fn add(&mut self, opening: &TokenReference, closing: &TokenReference, kind: Kind) {
        let place = byte(opening);
        while self.open.last().is_some_and(|open| open.end < place) {
            self.open.pop();
        }
        let outer = self.open.iter().position(|open| open.is_function);
        let around = outer
            .and_then(|position| self.open.get(position))
            .and_then(|open| self.blocks.get(open.index))
            .map(|block| block.outermost.clone());
        let inside = self.open.len() - outer.unwrap_or(0);
        let is_function = matches!(kind, Kind::Function(_));
        let function_name = match kind {
            Kind::Function(name) => name,
            Kind::Other => None,
        };
        let (level, outermost) = match around {
            Some(outermost) => (inside, outermost),
            None if is_function => (0, function_name.clone().map_or(Outermost::Anonymous, Outermost::Named)),
            None => (inside + 1, Outermost::TopLevel),
        };
        self.open.push(Open { index: self.blocks.len(), end: byte(closing), is_function });
        self.blocks.push(Block { line: line(opening), end_line: line(closing), function_name, level, outermost });
    }

    fn add_function(&mut self, opening: &TokenReference, body: &ast::FunctionBody, name: Option<String>) {
        self.add(opening, body.end_token(), Kind::Function(name));
    }

    /// Keeps `name` for the function that `value` starts with, if it does.
    fn store(&mut self, name: impl FnOnce() -> String, value: Option<&ast::Expression>) {
        let first = value.and_then(|value| value.tokens().next());
        let is_function =
            |token: &&TokenReference| matches!(token.token_type(), TokenType::Symbol { symbol: Symbol::Function });
        if let Some(token) = first.filter(is_function) {
            self.stored_names.insert(byte(token), name());
        }
    }

    /// Stores the first name of a declaration for its first value.
    fn declare<'ast>(
        &mut self,
        mut names: impl Iterator<Item = &'ast TokenReference>,
        mut values: impl Iterator<Item = &'ast ast::Expression>,
    ) {
        if let Some(name) = names.next() {
            self.store(|| name.token().to_string(), values.next());
        }
    }
}

impl Visitor for BlockReader {
    fn visit_local_assignment(&mut self, node: &ast::LocalAssignment) {
        self.declare(node.names().iter(), node.expressions().iter());
    }

    fn visit_const_assignment(&mut self, node: &luau::ConstAssignment) {
        self.declare(node.names().iter(), node.expressions().iter());
    }

    fn visit_assignment(&mut self, node: &ast::Assignment) {
        if let Some(variable) = node.variables().iter().last() {
            self.store(|| target_name(&words(variable)), node.expressions().iter().next());
        }
    }

    fn visit_field(&mut self, node: &ast::Field) {
        match node {
            ast::Field::NameKey { key, value, .. } => self.store(|| key.token().to_string(), Some(value)),
            ast::Field::ExpressionKey { key, value, .. } => {
                self.store(|| format!("[{}]", words(key).concat()), Some(value));
            }
            _ => {}
        }
    }

    fn visit_function_declaration(&mut self, node: &ast::FunctionDeclaration) {
        self.add_function(node.function_token(), node.body(), Some(words(node.name()).concat()));
    }

    fn visit_local_function(&mut self, node: &ast::LocalFunction) {
        self.add_function(node.function_token(), node.body(), Some(node.name().token().to_string()));
    }

    fn visit_const_function(&mut self, node: &luau::ConstFunction) {
        self.add_function(node.function_token(), node.body(), Some(node.name().token().to_string()));
    }

    fn visit_exported_function(&mut self, node: &luau::ExportedFunction) {
        self.add_function(node.function_token(), node.body(), Some(node.name().token().to_string()));
    }

    fn visit_type_function(&mut self, node: &luau::TypeFunction) {
        let name = node.function_name().token().to_string();
        self.add_function(node.function_token(), node.function_body(), Some(name));
    }

    fn visit_anonymous_function(&mut self, node: &ast::AnonymousFunction) {
        let name = self.stored_names.remove(&byte(node.function_token()));
        self.add_function(node.function_token(), node.body(), name);
    }

    fn visit_do(&mut self, node: &ast::Do) {
        self.add(node.do_token(), node.end_token(), Kind::Other);
    }

    fn visit_if(&mut self, node: &ast::If) {
        self.add(node.if_token(), node.end_token(), Kind::Other);
    }

    fn visit_while(&mut self, node: &ast::While) {
        self.add(node.while_token(), node.end_token(), Kind::Other);
    }

    fn visit_numeric_for(&mut self, node: &ast::NumericFor) {
        self.add(node.for_token(), node.end_token(), Kind::Other);
    }

    fn visit_generic_for(&mut self, node: &ast::GenericFor) {
        self.add(node.for_token(), node.end_token(), Kind::Other);
    }

    fn visit_repeat(&mut self, node: &ast::Repeat) {
        self.add(node.repeat_token(), node.until_token(), Kind::Other);
    }
}

/// Collects the [`Outline`] as the tree is walked.
#[derive(Default)]
struct OutlineReader<'ast> {
    /// How many bytes of the text come before what the library read.
    shift: usize,
    /// The first word of the file.
    first: Option<&'ast TokenReference>,
    outline: Outline,
    /// The words that open and close each block.
    scopes: Vec<Span>,
    /// The places, among the bindings, of those that end with the block they are declared in.
    locals: Vec<usize>,
}

impl OutlineReader<'_> {
    /// Where `token` starts. The library gives the start of the file to the words it makes up.
    fn at(&self, token: &TokenReference) -> usize {
        let is_first = || self.first.is_some_and(|first| std::ptr::eq(first, token));
        if byte(token) == 0 && !is_first() { NOWHERE } else { byte(token) + self.shift }
    }

    /// The same; nothing for a word that the library makes up, such as a `]` that is missing.
    fn known(&self, token: &TokenReference) -> Option<usize> {
        Some(self.at(token)).filter(|&at| at != NOWHERE)
    }

    /// Where the first and the last word of `node` start. The library does not give the two brackets
    /// of a pair at their places, hence the search. From the end: the library moves all the words that
    /// are left each time it takes the first one.
    fn span(&self, node: &impl Node) -> Option<Span> {
        let places = node.tokens().map(|token| self.at(token)).filter(|&at| at != NOWHERE);
        places.rfold(None, |found, at| match found {
            Some((first, last)) if at < first => Some((at, last)),
            Some((first, last)) if at > last => Some((first, at)),
            Some(span) => Some(span),
            None => Some((at, at)),
        })
    }

    /// The bounds of `target` when it is a path.
    fn path(&self, target: &ast::Var) -> Option<Span> {
        let (name, suffixes) = match target {
            ast::Var::Name(name) => return self.known(name).map(|at| (at, at)),
            ast::Var::Expression(expression) => match expression.prefix() {
                ast::Prefix::Name(name) => (name, expression.suffixes()),
                _ => return None,
            },
            _ => return None,
        };
        let first = self.known(name)?;
        let mut last = first;
        for suffix in suffixes {
            last = match suffix {
                ast::Suffix::Index(ast::Index::Dot { name, .. }) => self.known(name)?,
                ast::Suffix::Index(ast::Index::Brackets { brackets, .. }) => self.known(brackets.tokens().1)?,
                _ => return None,
            };
        }
        Some((first, last))
    }

    /// Keeps the names of the path that starts with `prefix`, up to the first call.
    fn path_names<'ast>(&mut self, prefix: &ast::Prefix, suffixes: impl Iterator<Item = &'ast ast::Suffix>) {
        let ast::Prefix::Name(name) = prefix else { return };
        let start = self.at(name);
        self.outline.path_names.push((start, start));
        for suffix in suffixes {
            match suffix {
                ast::Suffix::Index(ast::Index::Dot { name, .. }) => {
                    self.outline.path_names.push((self.at(name), start));
                }
                ast::Suffix::Index(_) => {}
                _ => break,
            }
        }
    }

    /// The bounds of `target` when it is a path; keeps the names whose content it writes, those
    /// before a call left out.
    fn target(&mut self, target: &ast::Var) -> Option<Span> {
        if let ast::Var::Expression(expression) = target {
            let mut name = match expression.prefix() {
                ast::Prefix::Name(name) => Some(self.at(name)),
                _ => None,
            };
            let mut filled = Vec::new();
            for suffix in expression.suffixes() {
                match suffix {
                    ast::Suffix::Index(ast::Index::Dot { name: field, .. }) => name = Some(self.at(field)),
                    ast::Suffix::Index(_) => filled.extend(name.take()),
                    _ => {
                        filled.clear();
                        name = None;
                    }
                }
            }
            self.outline.filled.append(&mut filled);
        }
        self.path(target)
    }

    fn scope(&mut self, opening: &TokenReference, closing: &TokenReference) {
        self.scopes.push((self.at(opening), self.at(closing)));
    }

    fn bind(&mut self, name: &TokenReference, from: usize, to: usize, origin: Origin) {
        let name = self.at(name);
        self.outline.bindings.push(Binding { name, from, to, origin });
    }

    fn local(&mut self, name: &TokenReference, from: usize, origin: Origin) {
        self.locals.push(self.outline.bindings.len());
        self.bind(name, from, NOWHERE, origin);
    }

    fn declare(
        &mut self,
        keyword: &TokenReference,
        names: &Punctuated<TokenReference>,
        has_type: bool,
        values: &Punctuated<ast::Expression>,
    ) {
        let keyword = self.at(keyword);
        let first = values.iter().next().and_then(|value| self.span(value));
        let last = values.iter().last().and_then(|value| self.span(value));
        let value = first.map(|found| found.0).filter(|_| !has_type);
        for (rank, name) in names.iter().enumerate() {
            let origin = value.filter(|_| rank == 0).map_or(Origin::Other, Origin::Value);
            self.local(name, keyword, origin);
        }
        let names = names.iter().map(|name| self.at(name)).collect();
        let values = first.zip(last).map(|(first, last)| (first.0, last.1));
        self.outline.declarations.push(Declaration { keyword, names, values });
    }

    fn function(&mut self, keyword: &TokenReference, body: &ast::FunctionBody) {
        let (from, to) = (self.at(keyword), self.at(body.end_token()));
        self.scopes.push((from, to));
        let names = body.parameters().iter().filter_map(|parameter| match parameter {
            ast::Parameter::Name(name) => Some(name),
            _ => None,
        });
        let function = self.outline.functions.len();
        let mut parameters = Vec::new();
        for (position, name) in names.enumerate() {
            parameters.push(self.at(name));
            self.bind(name, from, to, Origin::Parameter { function, position });
        }
        let closing = self.at(body.parameters_parentheses().tokens().1);
        self.outline.functions.push(Function { keyword: from, parameters, closing, end: to });
    }

    /// Gives to each local the end of the narrowest block around it.
    fn finish(mut self) -> Outline {
        self.scopes.sort_unstable();
        for &number in &self.locals {
            let Some(binding) = self.outline.bindings.get_mut(number) else { continue };
            let from = binding.from;
            let opened = self.scopes.partition_point(|&(open, _)| open < from);
            let around = self.scopes.iter().take(opened).rfind(|&&(_, close)| from < close);
            binding.to = around.map_or(NOWHERE, |found| found.1);
        }
        self.outline
    }
}

impl Visitor for OutlineReader<'_> {
    fn visit_expression(&mut self, node: &ast::Expression) {
        let ast::Expression::BinaryOperator { lhs, binop, rhs } = node else { return };
        let (ast::Expression::Var(left), ast::BinOp::TwoEqual(_) | ast::BinOp::TildeEqual(_)) = (&**lhs, binop) else {
            return;
        };
        if let (Some(left), Some(right)) = (self.path(left), self.span(rhs)) {
            self.outline.comparisons.push(Comparison { left, right });
        }
    }

    fn visit_var(&mut self, node: &ast::Var) {
        match node {
            ast::Var::Name(name) => self.outline.path_names.push((self.at(name), self.at(name))),
            ast::Var::Expression(expression) => self.path_names(expression.prefix(), expression.suffixes()),
            _ => {}
        }
    }

    fn visit_function_call(&mut self, node: &ast::FunctionCall) {
        self.path_names(node.prefix(), node.suffixes());
    }

    fn visit_assignment(&mut self, node: &ast::Assignment) {
        let targets = node.variables().iter().map(|target| self.target(target)).collect();
        let values = node.expressions().iter().filter_map(|value| self.span(value)).collect();
        self.outline.assignments.push(Assignment { targets, values, is_compound: false });
    }

    fn visit_compound_assignment(&mut self, node: &CompoundAssignment) {
        let (targets, values) = (vec![self.target(node.lhs())], self.span(node.rhs()).into_iter().collect());
        self.outline.assignments.push(Assignment { targets, values, is_compound: true });
    }

    fn visit_field(&mut self, node: &ast::Field) {
        if let ast::Field::NameKey { key, .. } = node {
            self.outline.keys.push(self.at(key));
        }
    }

    fn visit_local_assignment(&mut self, node: &ast::LocalAssignment) {
        let has_type = node.type_specifiers().any(|one| one.is_some());
        self.declare(node.local_token(), node.names(), has_type, node.expressions());
    }

    fn visit_const_assignment(&mut self, node: &luau::ConstAssignment) {
        let has_type = node.type_specifiers().any(|one| one.is_some());
        self.declare(node.const_token(), node.names(), has_type, node.expressions());
    }

    fn visit_local_function(&mut self, node: &ast::LocalFunction) {
        self.local(node.name(), self.at(node.local_token()), Origin::Other);
        self.function(node.function_token(), node.body());
    }

    fn visit_const_function(&mut self, node: &luau::ConstFunction) {
        self.local(node.name(), self.at(node.const_token()), Origin::Other);
        self.function(node.function_token(), node.body());
    }

    fn visit_exported_function(&mut self, node: &luau::ExportedFunction) {
        self.function(node.function_token(), node.body());
    }

    fn visit_type_function(&mut self, node: &luau::TypeFunction) {
        self.function(node.function_token(), node.function_body());
    }

    fn visit_function_declaration(&mut self, node: &ast::FunctionDeclaration) {
        self.function(node.function_token(), node.body());
    }

    fn visit_anonymous_function(&mut self, node: &ast::AnonymousFunction) {
        self.function(node.function_token(), node.body());
    }

    fn visit_do(&mut self, node: &ast::Do) {
        self.scope(node.do_token(), node.end_token());
    }

    fn visit_while(&mut self, node: &ast::While) {
        self.outline.loop_words.push(self.at(node.do_token()));
        self.scope(node.do_token(), node.end_token());
    }

    fn visit_repeat(&mut self, node: &ast::Repeat) {
        self.scope(node.repeat_token(), node.until_token());
    }

    fn visit_if(&mut self, node: &ast::If) {
        let branches = node.else_if().map_or(&[][..], Vec::as_slice);
        let mut opening = node.then_token();
        for branch in branches {
            self.scope(opening, branch.else_if_token());
            opening = branch.then_token();
            self.outline.else_if_words.push(self.at(opening));
        }
        if let Some(other) = node.else_token() {
            self.scope(opening, other);
            opening = other;
        }
        self.scope(opening, node.end_token());
    }

    fn visit_numeric_for(&mut self, node: &ast::NumericFor) {
        let (body, end) = (self.at(node.do_token()), self.at(node.end_token()));
        self.outline.loop_words.push(body);
        self.scopes.push((body, end));
        let origin = self.span(node.start()).map_or(Origin::Other, |found| Origin::Count(found.0, body));
        self.bind(node.index_variable(), body, end, origin);
    }

    fn visit_generic_for(&mut self, node: &ast::GenericFor) {
        let (body, end) = (self.at(node.do_token()), self.at(node.end_token()));
        self.outline.loop_words.push(body);
        self.scopes.push((body, end));
        let list = node.expressions().iter().next().and_then(|value| self.span(value)).map(|found| found.0);
        for (rank, name) in node.names().iter().enumerate() {
            let origin = match (rank, list) {
                (0, Some(list)) => Origin::Key(list, body),
                (1, Some(list)) => Origin::Element(list, body),
                _ => Origin::Other,
            };
            self.bind(name, body, end, origin);
        }
    }
}

/// The words of `code`, spaces and comments left out; the words that are not Luau are skipped.
fn significant(code: &str) -> Vec<Token> {
    let tokens = match Lexer::new(code, LuaVersion::luau()).collect() {
        LexerResult::Ok(tokens) | LexerResult::Recovered(tokens, _) => tokens,
        LexerResult::Fatal(_) => Vec::new(),
    };
    let is_word = |token: &Token| !token.token_type().is_trivia() && *token.token_type() != TokenType::Eof;
    tokens.into_iter().filter(is_word).collect()
}

fn is_global_table(token: &Token) -> bool {
    match token.token_type() {
        TokenType::Identifier { identifier } => identifier.as_str() == "_G",
        TokenType::InterpolatedString { literal, .. } => {
            literal.split(|letter: char| !(letter.is_alphanumeric() || letter == '_')).any(|word| word == "_G")
        }
        _ => false,
    }
}

/// The lines of `code` that concern shared names. After a byte order mark (`marked`), nothing of the
/// first line starts it.
fn lines(code: &str, marked: bool) -> BTreeMap<usize, Line> {
    let tokens = significant(code);
    let mut found: BTreeMap<usize, Line> = BTreeMap::new();
    for (index, token) in tokens.iter().enumerate() {
        let number = token.start_position().line();
        if is_global_table(token) {
            found.entry(number).or_default().uses_global_table = true;
        }
        let start = token.start_position().bytes();
        let starts_line = match start.checked_sub(1) {
            Some(before) => code.as_bytes().get(before) == Some(&b'\n'),
            None => !marked,
        };
        if !starts_line {
            continue;
        }
        let rest: Vec<&Token> =
            tokens.iter().skip(index + 1).take_while(|next| next.start_position().line() == number).collect();
        let write = write_of(code, token, &rest);
        let declared = declared_by(code, token, &rest);
        if write.is_some() || !declared.is_empty() {
            let entry = found.entry(number).or_default();
            (entry.write, entry.declared) = (write, declared);
        }
    }
    found
}

fn name_of(token: &Token) -> Option<String> {
    let text = token.to_string();
    starts_name(&text).then_some(text)
}

/// The write that `first` starts, `rest` being the words that follow it on its line.
fn write_of(code: &str, first: &Token, rest: &[&Token]) -> Option<Write> {
    let after = |token: &Token| code.get(token.end_position().bytes()..).unwrap_or_default();
    match (first.token_type(), rest) {
        (TokenType::Identifier { identifier }, [equals, ..]) => {
            let is_equals = matches!(equals.token_type(), TokenType::Symbol { symbol: Symbol::Equal });
            let has_value = !after(equals).is_empty() && !after(equals).starts_with(['\r', '\n']);
            (is_equals && has_value).then(|| Write::Variable(identifier.as_str().to_owned()))
        }
        (TokenType::Symbol { symbol: Symbol::Function }, [name, parenthesis, ..]) => {
            let one_space = code.get(first.end_position().bytes()..name.start_position().bytes()) == Some(" ");
            let is_call =
                parenthesis.to_string() == "(" && name.end_position().bytes() == parenthesis.start_position().bytes();
            name_of(name).filter(|_| one_space && is_call).map(Write::Function)
        }
        _ => None,
    }
}

/// The names that the line starting with `first` declares local to the file
/// (`local a, b: number = 1, 2`, `local function run()`).
fn declared_by(code: &str, first: &Token, rest: &[&Token]) -> Vec<String> {
    let is_declaration = matches!(first.to_string().as_str(), "local" | "const")
        && code.get(first.end_position().bytes()..).is_some_and(|after| after.starts_with(' '));
    if !is_declaration {
        return Vec::new();
    }
    let rest = match rest {
        [function, after @ ..] if function.to_string() == "function" => after,
        _ => rest,
    };
    let mut names = Vec::new();
    // The name that starts the piece being read, and whether its first word is still to come.
    let (mut name, mut at_start) = (None, true);
    let mut depth = 0_usize;
    for token in rest {
        if at_start {
            (name, at_start) = (name_of(token), false);
        }
        let mark = match token.token_type() {
            TokenType::Symbol { symbol } => symbol.to_string(),
            _ => continue,
        };
        let mut previous = ' ';
        for letter in mark.chars() {
            match letter {
                '(' | '{' | '<' => depth += 1,
                ')' | '}' => depth = depth.saturating_sub(1),
                '>' if previous != '-' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => {
                    names.extend(name.take());
                    at_start = true;
                }
                '=' if depth == 0 => {
                    names.extend(name.take());
                    return names;
                }
                _ => {}
            }
            previous = letter;
        }
    }
    if depth == 0 {
        names.extend(name);
    }
    names
}

/// What the library says of a place of `code` that it cannot read.
fn fault_of(error: &full_moon::Error, end: (usize, usize)) -> Fault {
    let place = error.range().0;
    let (said, word) = match error {
        full_moon::Error::AstError(error) => (error.error_message().to_owned(), error.token().to_string()),
        full_moon::Error::TokenizerError(error) => (error.error().to_string(), String::new()),
    };
    explained(end, (place.line(), place.character()), &said, &word)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn printed(text: &str) -> String {
        parse_fallible(text, LuaVersion::luau()).ast().to_string()
    }

    fn told(text: &str) -> Vec<(usize, usize, String, usize)> {
        let tree = Tree::read(text);
        assert_eq!(tree.faults(), [], "{text}");
        let blocks = tree.blocks().iter();
        blocks.map(|one| (one.line, one.end_line, one.function_name.clone().unwrap_or_default(), one.level)).collect()
    }

    const CORRECT: &str = "#!/usr/bin/env lune\n--!strict\nconst LIMIT: number = 3\ntype Pair<T = string> = { T }\n\
        @native\nlocal function run(value: number): string\n\tfor index = 1, value do\n\t\tif index > 1 then continue end\n\
        \tend\n\treturn `v {value} é`\nend\ncount += 1 -- done\n";

    #[test]
    fn correct_files_are_read_and_written_back_byte_for_byte() {
        for text in [CORRECT.to_owned(), CORRECT.replace('\n', "\r\n")] {
            assert_eq!(Tree::read(&text).faults(), []);
            assert_eq!(printed(&text), text);
            assert_eq!(told(&text), [(6, 11, "run".to_owned(), 0), (7, 9, String::new(), 1), (8, 8, String::new(), 2)]);
        }
    }

    #[test]
    fn a_byte_order_mark_is_taken_off_and_lines_keep_their_numbers() {
        assert_ne!(parse_fallible("\u{feff}x = 1\n", LuaVersion::luau()).errors(), []);
        let tree = Tree::read("\u{feff}a = _G\nfunction f()\nend\n");
        assert_eq!(tree.faults(), []);
        assert_eq!((tree.blocks()[0].line, tree.blocks()[0].end_line), (2, 3));
        assert_eq!(tree.lines()[&1], Line { uses_global_table: true, ..Line::default() });
    }

    #[test]
    fn too_deep_a_file_is_given_up_without_a_crash() {
        let chain = format!("x = \"x\"{}\nfunction f()\nend\n", " .. \"x\"".repeat(200));
        let nested = format!("{}{}", "do\n".repeat(200), "end\n".repeat(200));
        for text in [chain, nested] {
            let tree = Tree::read(&text);
            assert!(tree.faults().iter().any(|fault| fault.what.contains("recursion depth")), "{:?}", tree.faults());
            assert_eq!(tree.blocks(), []);
        }
        // The lines are still read.
        let tree = Tree::read(&format!("x = 1{}\ny = 2\n", " .. 1".repeat(200)));
        assert_eq!(tree.lines()[&2].write, Some(Write::Variable("y".to_owned())));
    }

    #[test]
    fn a_badly_written_file_has_errors_and_no_blocks() {
        for text in ["end\n", "function f()\n", "if a then\nuntil b\n", "for i do end end\n", "a = \"b\ncount = 1\n"] {
            let tree = Tree::read(text);
            assert!(!tree.faults().is_empty(), "{text}");
            assert_eq!(tree.blocks(), [], "{text}");
        }
        assert_eq!(Tree::read("a = \"b\ncount = 1\n").lines()[&2].write, Some(Write::Variable("count".to_owned())));
        // Neither does a character that Luau has not silence the other lines.
        let tree = Tree::read("a = 1 ? 2\n\u{7f}\ncount = _G\n");
        assert_ne!(tree.faults(), []);
        let write = Some(Write::Variable("count".to_owned()));
        assert_eq!(tree.lines()[&3], Line { write, uses_global_table: true, ..Line::default() });
    }

    #[test]
    fn levels_count_from_the_outermost_function() {
        let text = "function a()\n  if x then\n    f(function()\n      while y do end\n    end)\n  end\nend\n\
                    repeat until (function() end)\n";
        let levels: Vec<usize> = told(text).into_iter().map(|one| one.3).collect();
        assert_eq!(levels, [0, 1, 2, 3, 1, 0]);
    }

    #[test]
    fn an_if_expression_is_no_block() {
        assert_eq!(told("x = if a then b elseif c then d else e\ny = { if a then 1 else 2 }\n"), []);
    }

    #[test]
    fn functions_take_the_name_they_are_given_or_stored_in() {
        let text = "function a.b:c() end\nlocal d = function() end\nt.e = function() end\n\
                    t = { f = function() end, [\"g\"] = function() end }\nconst h = function() end\nexport local o = function() end\n\
                    local i: (number) -> () = function() end\nx, t[1].j = function() end\nk ..= function() end\n\
                    run(function() end)\nl = (function() end)\nlocal m, n = function() end\n";
        let names: Vec<String> = told(text).into_iter().map(|one| one.2).collect();
        assert_eq!(names, ["a.b:c", "d", "t.e", "f", "[\"g\"]", "h", "o", "i", "t[1].j", "", "", "", "m"]);
    }

    #[test]
    fn lines_tell_the_writes_that_start_them() {
        let text = "a = 1\n  b = 1\nc =\nd == 1\nfunction e()\nend\nfunction f<T>()\nend\nlocal g, h: (x: n) -> y, i = 1\n\
                    local function j()\nend\nprint(_G, `{x} _G`)\n-- k = 1\n";
        let tree = Tree::read(text);
        let writes: Vec<(usize, &Write)> =
            tree.lines().iter().filter_map(|(&number, one)| Some((number, one.write.as_ref()?))).collect();
        assert_eq!(writes, [(1, &Write::Variable("a".to_owned())), (5, &Write::Function("e".to_owned()))]);
        assert_eq!(tree.lines()[&9].declared, ["g", "h", "i"]);
        assert_eq!(tree.lines()[&10].declared, ["j"]);
        assert!(tree.lines()[&12].uses_global_table);
        assert!(!tree.lines().contains_key(&13));
    }

    /// The words of `text` that `outline` bounds with `span`.
    fn cut(text: &str, (first, last): Span) -> &str {
        let after = text.get(last..).unwrap();
        let end = match after.find(|letter: char| !letter.is_alphanumeric()) {
            // A mark is one letter long.
            Some(0) => last + 1,
            Some(length) => last + length,
            None => text.len(),
        };
        text.get(first..end).unwrap()
    }

    /// The word of `text` at the byte `at`.
    fn word(text: &str, at: usize) -> &str {
        cut(text, (at, at))
    }

    #[test]
    fn an_outline_bounds_each_function_and_its_parameters() {
        for mark in ["", "\u{feff}"] {
            let text = format!("{mark}local function f(a: (x: n) -> y, b)\n  return function(c, ...) end\nend\n");
            let tree = Tree::read(&text);
            let functions = &tree.outline().functions;
            let names =
                functions.iter().map(|one| one.parameters.iter().map(|&at| word(&text, at)).collect::<Vec<_>>());
            assert_eq!(names.collect::<Vec<_>>(), [vec!["a", "b"], vec!["c"]]);
            assert!(
                functions.iter().all(|one| word(&text, one.keyword) == "function" && word(&text, one.end) == "end")
            );
            let after =
                functions.iter().map(|one| text.get(one.closing..).unwrap().chars().take(3).collect::<String>());
            assert_eq!(after.collect::<Vec<_>>(), [")\n ", ") e"]);
        }
    }

    #[test]
    fn a_missing_word_is_past_the_text() {
        let text = "local t = { f = function(a, b) local z = a";
        let outline = Tree::read(text).outline().clone();
        assert_eq!(outline.functions.len(), 1, "{outline:?}");
        assert_eq!(outline.functions[0].end, NOWHERE);
        assert!(outline.bindings.iter().all(|one| one.to == NOWHERE), "{outline:?}");
        let values = outline.declarations.iter().filter_map(|one| one.values);
        assert!(values.clone().count() > 0 && values.clone().all(|(first, _)| first > 0), "{outline:?}");

        // The first word of a file is a real one.
        let outline = Tree::read("function f() end").outline().clone();
        assert_eq!((outline.functions[0].keyword, outline.functions[0].end), (0, 13));
    }

    #[test]
    fn an_outline_bounds_targets_and_values() {
        let text = "a, b.c[1].d = f(x), -- note\n  g + h\nf().i, j = 1, 2\nk[l] += (m)\nlocal n = 1\n";
        let tree = Tree::read(text);
        let told: Vec<(Vec<&str>, Vec<&str>)> = tree
            .outline()
            .assignments
            .iter()
            .map(|one| {
                let targets = one.targets.iter().map(|target| target.map_or("", |span| cut(text, span)));
                (targets.collect(), one.values.iter().map(|&span| cut(text, span)).collect())
            })
            .collect();
        let first = (vec!["a", "b.c[1].d"], vec!["f(x)", "g + h"]);
        assert_eq!(told, [first, (vec!["", "j"], vec!["1", "2"]), (vec!["k[l]"], vec!["(m)"])]);
        assert!(tree.outline().assignments.iter().map(|one| one.is_compound).eq([false, false, true]));
        let filled: Vec<&str> = tree.outline().filled.iter().map(|&at| word(text, at)).collect();
        assert_eq!(filled, ["c", "k"]);
    }

    #[test]
    fn an_outline_tells_where_a_path_starts() {
        let text = "a.b[c.d].e = f.g(h).i\nj:k(l.m)\n(n).o = p\n";
        let tree = Tree::read(text);
        let mut told: Vec<(&str, &str)> =
            tree.outline().path_names.iter().map(|&(at, start)| (word(text, at), word(text, start))).collect();
        told.sort_unstable();
        let expected = "aa ba cc dc ea ff gf hh jj ll ml nn pp";
        assert_eq!(told.iter().map(|(name, start)| format!("{name}{start}")).collect::<Vec<_>>().join(" "), expected);
    }

    #[test]
    fn an_outline_bounds_declarations_and_keys() {
        let text = "local a, b: n = { c = 1, [d] = 2 },\n  e\nconst f = 3\nlocal g\n";
        let tree = Tree::read(text);
        let declarations = tree.outline().declarations.iter();
        let told: Vec<(Vec<&str>, Option<&str>)> = declarations
            .map(|one| (one.names.iter().map(|&at| word(text, at)).collect(), one.values.map(|span| cut(text, span))))
            .collect();
        let first = (vec!["a", "b"], Some("{ c = 1, [d] = 2 },\n  e"));
        assert_eq!(told, [first, (vec!["f"], Some("3")), (vec!["g"], None)]);
        assert_eq!(tree.outline().keys.iter().map(|&at| word(text, at)).collect::<Vec<_>>(), ["c"]);
    }

    #[test]
    fn an_outline_bounds_comparisons_of_a_path() {
        let text = "x = a.b == c + 1 or not d == d\ny = e + f ~= f\nz = g == h == i\n";
        let tree = Tree::read(text);
        let comparisons = tree.outline().comparisons.iter();
        let told: Vec<(&str, &str)> = comparisons.map(|one| (cut(text, one.left), cut(text, one.right))).collect();
        assert_eq!(told, [("a.b", "c + 1"), ("g", "h")]);
    }

    #[test]
    fn an_outline_tells_the_branches_and_the_loops() {
        let text = "if a then\nelseif if b then c else d then\nend\nwhile e do end\nfor f in g do end\ndo end\n";
        let outline = &Tree::read(text).outline;
        assert_eq!(outline.else_if_words, [text.rfind("then").unwrap()]);
        let loops = [text.find("do").unwrap(), text.find("g do").unwrap() + 2];
        assert_eq!(outline.loop_words, loops);
    }
}
