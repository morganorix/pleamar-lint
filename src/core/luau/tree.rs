//! The tree of a Luau file, read by the `full_moon` library. No other file of `src/` names it, and
//! nothing of it goes out of here: replacing the library touches this file only.
//!
//! A byte order mark is taken off before the reading; lines keep their numbers.
//!
//! A file that is not well written gives a partial tree and [`Tree::errors`], which are no findings.
//! The library also gives up past about 60 things nested in one another (`"x" .. "x" .. …`, or blocks)
//! and says so in the errors: it does not crash. Either way [`Tree::blocks`] is empty, since a partial
//! tree would tell wrong lengths and levels: nothing is said of the blocks of such a file, a long
//! chain far from any function included. [`Tree::lines`] is read from the words of the whole file, so
//! it does not depend on the errors.

use super::starts_name;
use full_moon::ast::{self, luau};
use full_moon::node::Node;
use full_moon::tokenizer::{Lexer, LexerResult, Symbol, Token, TokenReference, TokenType};
use full_moon::visitors::Visitor;
use full_moon::{LuaVersion, parse_fallible};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Display;

/// The stack a file is read on. The library recurses up to its own limit, which takes more than the
/// 2 MiB of an ordinary thread.
const STACK: usize = 16 << 20;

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

/// What bounds the pieces of a file, told by the bytes of the text where their words start.
#[derive(Debug, Clone, Default)]
pub struct Outline {
    /// The `function` and the `end` of each function, in the order they open.
    pub functions: Vec<(usize, usize)>,
    /// The names, in the order they are declared.
    pub bindings: Vec<Binding>,
    /// The `do` of each `for` and `while`.
    pub loop_words: Vec<usize>,
    /// The two brackets of each pair.
    pub pairs: Vec<(usize, usize)>,
    /// The last word of the widest expression starting at each byte.
    pub expression_ends: HashMap<usize, usize>,
    /// From the `local`, `const` or `for` of a declaration to the word that ends its names and types.
    pub heads: Vec<(usize, usize)>,
}

/// A Luau file, read.
#[derive(Debug, Clone, Default)]
pub struct Tree {
    errors: Vec<String>,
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
                Err(error) => Self { errors: vec![format!("no thread to read the file: {error}")], ..Self::default() },
            }
        })
    }

    fn read_on_this_stack(text: &str) -> Self {
        let code = text.strip_prefix('\u{feff}').unwrap_or(text);
        let parsed = parse_fallible(code, LuaVersion::luau());
        let errors: Vec<String> = parsed.errors().iter().map(ToString::to_string).collect();
        let mut reader = BlockReader::default();
        if errors.is_empty() {
            reader.visit_ast(parsed.ast());
        }
        let mut outline = OutlineReader::default();
        outline.visit_ast(parsed.ast());
        outline.outline.pairs = pairs(code);
        let outline = outline.finish(text.len() - code.len());
        Self { errors, blocks: reader.blocks, lines: lines(code, code.len() != text.len()), outline }
    }

    /// Why the tree is partial; empty when the whole file was read.
    #[must_use]
    pub fn errors(&self) -> &[String] {
        &self.errors
    }

    /// The blocks, in the order they open; none when there are errors.
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// The bounds of its pieces; only what could be read when there are errors.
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

/// The first and the last byte where a word of `node` starts. The library does not give the two
/// brackets of a pair at their places, hence the search.
fn bounds(node: &impl Node) -> Option<(usize, usize)> {
    node.tokens().map(byte).fold(None, |found, at| {
        let (first, last) = found.unwrap_or((at, at));
        Some((first.min(at), if at > last { at } else { last }))
    })
}

/// The brackets of `code` two by two. The library keeps the pairs in its nodes but its walk does not
/// give them, so they are matched among its words.
fn pairs(code: &str) -> Vec<(usize, usize)> {
    let (mut open, mut found) = (Vec::new(), Vec::new());
    for token in significant(code) {
        let TokenType::Symbol { symbol } = token.token_type() else { continue };
        let at = token.start_position().bytes();
        match symbol {
            Symbol::LeftParen | Symbol::LeftBrace | Symbol::LeftBracket => open.push(at),
            Symbol::RightParen | Symbol::RightBrace | Symbol::RightBracket => {
                found.extend(open.pop().map(|opening| (opening, at)));
            }
            _ => {}
        }
    }
    found
}

/// Collects the [`Outline`] as the tree is walked.
#[derive(Default)]
struct OutlineReader {
    outline: Outline,
    /// The bytes of the words that open and close each block.
    scopes: Vec<(usize, usize)>,
    /// The places, among the bindings, of those that end with the block they are declared in.
    locals: Vec<usize>,
}

impl OutlineReader {
    fn scope(&mut self, opening: &TokenReference, closing: &TokenReference) {
        self.scopes.push((byte(opening), byte(closing)));
    }

    fn bind(&mut self, name: &TokenReference, from: usize, to: usize, origin: Origin) {
        let name = byte(name);
        self.outline.bindings.push(Binding { name, from, to, origin });
    }

    fn local(&mut self, name: &TokenReference, from: usize, origin: Origin) {
        self.locals.push(self.outline.bindings.len());
        self.bind(name, from, !0, origin);
    }

    fn declaration<'ast>(
        &mut self,
        keyword: &TokenReference,
        names: impl Iterator<Item = &'ast TokenReference>,
        has_type: bool,
        equals: Option<&TokenReference>,
        value: Option<&ast::Expression>,
        last: Option<usize>,
    ) {
        let from = byte(keyword);
        let value = value.and_then(bounds).map(|found| found.0).filter(|_| !has_type);
        for (rank, name) in names.enumerate() {
            let origin = value.filter(|_| rank == 0).map_or(Origin::Other, Origin::Value);
            self.local(name, from, origin);
        }
        // Without `=`, the last word of the declaration is still one of its names or types.
        if let Some(end) = equals.map(byte).or_else(|| last.map(|at| at + 1)) {
            self.outline.heads.push((from, end));
        }
    }

    fn function(&mut self, keyword: &TokenReference, body: &ast::FunctionBody) {
        let (from, to) = (byte(keyword), byte(body.end_token()));
        let function = self.outline.functions.len();
        self.outline.functions.push((from, to));
        self.scopes.push((from, to));
        let names = body.parameters().iter().filter_map(|parameter| match parameter {
            ast::Parameter::Name(name) => Some(name),
            _ => None,
        });
        for (position, name) in names.enumerate() {
            self.bind(name, from, to, Origin::Parameter { function, position });
        }
    }

    /// Gives to each local the end of the narrowest block around it, and adds `shift` to every byte.
    fn finish(mut self, shift: usize) -> Outline {
        self.scopes.sort_unstable();
        for &number in &self.locals {
            let Some(binding) = self.outline.bindings.get_mut(number) else { continue };
            let from = binding.from;
            let around = self.scopes.iter().rfind(|&&(open, close)| open < from && from < close);
            binding.to = around.map_or(!0, |found| found.1);
        }
        let mut outline = self.outline;
        let moved = |at: usize| at.saturating_add(shift);
        for pair in outline.functions.iter_mut().chain(&mut outline.pairs).chain(&mut outline.heads) {
            *pair = (moved(pair.0), moved(pair.1));
        }
        for binding in &mut outline.bindings {
            (binding.name, binding.from, binding.to) = (moved(binding.name), moved(binding.from), moved(binding.to));
            binding.origin = match binding.origin {
                Origin::Value(at) => Origin::Value(moved(at)),
                Origin::Element(at, body) => Origin::Element(moved(at), moved(body)),
                Origin::Key(at, body) => Origin::Key(moved(at), moved(body)),
                Origin::Count(at, body) => Origin::Count(moved(at), moved(body)),
                other => other,
            };
        }
        for at in &mut outline.loop_words {
            *at = moved(*at);
        }
        outline.expression_ends =
            outline.expression_ends.into_iter().map(|(first, last)| (moved(first), moved(last))).collect();
        outline
    }
}

impl Visitor for OutlineReader {
    fn visit_expression(&mut self, node: &ast::Expression) {
        if let Some((first, last)) = bounds(node) {
            self.outline.expression_ends.entry(first).or_insert(last);
        }
    }

    fn visit_local_assignment(&mut self, node: &ast::LocalAssignment) {
        let has_type = node.type_specifiers().any(|one| one.is_some());
        let value = node.expressions().iter().next();
        let last = bounds(node).map(|found| found.1);
        self.declaration(node.local_token(), node.names().iter(), has_type, node.equal_token(), value, last);
    }

    fn visit_const_assignment(&mut self, node: &luau::ConstAssignment) {
        let has_type = node.type_specifiers().any(|one| one.is_some());
        let value = node.expressions().iter().next();
        let last = bounds(node).map(|found| found.1);
        self.declaration(node.const_token(), node.names().iter(), has_type, node.equal_token(), value, last);
    }

    fn visit_local_function(&mut self, node: &ast::LocalFunction) {
        self.local(node.name(), byte(node.local_token()), Origin::Other);
        self.function(node.function_token(), node.body());
    }

    fn visit_const_function(&mut self, node: &luau::ConstFunction) {
        self.local(node.name(), byte(node.const_token()), Origin::Other);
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
        self.outline.loop_words.push(byte(node.do_token()));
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
        }
        if let Some(other) = node.else_token() {
            self.scope(opening, other);
            opening = other;
        }
        self.scope(opening, node.end_token());
    }

    fn visit_numeric_for(&mut self, node: &ast::NumericFor) {
        let (body, end) = (byte(node.do_token()), byte(node.end_token()));
        self.outline.loop_words.push(body);
        self.scopes.push((body, end));
        self.outline.heads.push((byte(node.for_token()), byte(node.equal_token())));
        let origin = bounds(node.start()).map_or(Origin::Other, |found| Origin::Count(found.0, body));
        self.bind(node.index_variable(), body, end, origin);
    }

    fn visit_generic_for(&mut self, node: &ast::GenericFor) {
        let (body, end) = (byte(node.do_token()), byte(node.end_token()));
        self.outline.loop_words.push(body);
        self.scopes.push((body, end));
        self.outline.heads.push((byte(node.for_token()), byte(node.in_token())));
        let list = node.expressions().iter().next().and_then(bounds).map(|found| found.0);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn printed(text: &str) -> String {
        parse_fallible(text, LuaVersion::luau()).ast().to_string()
    }

    fn told(text: &str) -> Vec<(usize, usize, String, usize)> {
        let tree = Tree::read(text);
        assert_eq!(tree.errors(), [""; 0], "{text}");
        let blocks = tree.blocks().iter();
        blocks.map(|one| (one.line, one.end_line, one.function_name.clone().unwrap_or_default(), one.level)).collect()
    }

    const CORRECT: &str = "#!/usr/bin/env lune\n--!strict\nconst LIMIT: number = 3\ntype Pair<T = string> = { T }\n\
        @native\nlocal function run(value: number): string\n\tfor index = 1, value do\n\t\tif index > 1 then continue end\n\
        \tend\n\treturn `v {value} é`\nend\ncount += 1 -- done\n";

    #[test]
    fn correct_files_are_read_and_written_back_byte_for_byte() {
        for text in [CORRECT.to_owned(), CORRECT.replace('\n', "\r\n")] {
            assert_eq!(Tree::read(&text).errors(), [""; 0]);
            assert_eq!(printed(&text), text);
            assert_eq!(told(&text), [(6, 11, "run".to_owned(), 0), (7, 9, String::new(), 1), (8, 8, String::new(), 2)]);
        }
    }

    #[test]
    fn a_byte_order_mark_is_taken_off_and_lines_keep_their_numbers() {
        assert_ne!(parse_fallible("\u{feff}x = 1\n", LuaVersion::luau()).errors(), []);
        let tree = Tree::read("\u{feff}a = _G\nfunction f()\nend\n");
        assert_eq!(tree.errors(), [""; 0]);
        assert_eq!((tree.blocks()[0].line, tree.blocks()[0].end_line), (2, 3));
        assert_eq!(tree.lines()[&1], Line { uses_global_table: true, ..Line::default() });
    }

    #[test]
    fn too_deep_a_file_is_given_up_without_a_crash() {
        let chain = format!("x = \"x\"{}\nfunction f()\nend\n", " .. \"x\"".repeat(200));
        let nested = format!("{}{}", "do\n".repeat(200), "end\n".repeat(200));
        for text in [chain, nested] {
            let tree = Tree::read(&text);
            assert!(tree.errors().iter().any(|error| error.contains("recursion depth")), "{:?}", tree.errors());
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
            assert!(!tree.errors().is_empty(), "{text}");
            assert_eq!(tree.blocks(), [], "{text}");
        }
        assert_eq!(Tree::read("a = \"b\ncount = 1\n").lines()[&2].write, Some(Write::Variable("count".to_owned())));
        // Neither does a character that Luau has not silence the other lines.
        let tree = Tree::read("a = 1 ? 2\n\u{7f}\ncount = _G\n");
        assert_ne!(tree.errors(), [""; 0]);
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
}
