//! The calls of the logic that the engine allows only by a permission (`src/logic_luau.rs` of pleamar
//! 0.9.0-exp.17: `run`, `spawn`, `sys`, `sound`, `microphone`, `stream`, `canvas` and `pad`).

use crate::model::facts::engine_calls::{Called, Named, engine_calls, field, only_text, texts};
use crate::model::facts::luau_project::{Key, Place, Project};
use crate::model::facts::luau_reach::Later;
use crate::model::facts::permissions::Need;
use std::collections::BTreeSet;

/// What a call needs, and where its name is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::model) struct Needed {
    pub need: Need,
    /// The file of the call.
    pub caller: usize,
    /// The file and the line where the name is written: those of the call when it writes it.
    pub file: usize,
    pub line: usize,
    /// Whether the call has this name for certain.
    pub is_sure: bool,
    /// Whether a library and a part do it in their own folder without a permission (`canvas`).
    pub is_free_in_own_folder: bool,
    /// Whether the logic goes on when the engine refuses it.
    pub is_tried: bool,
}

/// All that the logic of `project` needs a permission for; what the code does not write is left out.
/// The arguments are read for the programs of `compared` alone, those that a permission allows with
/// arguments: following them all takes long.
pub(in crate::model) fn needed(project: &Project<'_, '_>, compared: &BTreeSet<&str>) -> Vec<Needed> {
    engine_calls(project).iter().flat_map(|call| needs_of(project, compared, call)).collect()
}

/// The arguments of the list at `place`; nothing when it cannot be read whole.
fn arguments(project: &Project<'_, '_>, place: Option<&Place>) -> Option<Vec<Option<String>>> {
    let Some(&place) = place else { return Some(Vec::new()) };
    let mut lists = project.lists(place)?;
    let list = lists.pop().filter(|list| lists.is_empty() && list.later == Later::Nothing)?;
    Some(list.items.into_iter().map(|item| only_text(project, item)).collect())
}

fn needs_of(project: &Project<'_, '_>, compared: &BTreeSet<&str>, call: &Called) -> Vec<Needed> {
    let at = |rank: usize| call.items.get(rank).copied();
    let given = |rank: usize| at(rank).map(|place| texts(project, place)).unwrap_or_default();
    let needed = |need: Need, one: &Named| Needed {
        need,
        caller: call.file,
        file: one.file,
        line: one.line,
        is_sure: one.is_sure,
        is_free_in_own_folder: call.function.starts_with("canvas."),
        is_tried: call.is_tried,
    };
    // What the call needs whatever it is given.
    let here = Named { file: call.file, line: call.line, text: String::new(), is_sure: true };
    let always = |name: &str| vec![needed(Need::Service(name.to_owned()), &here)];
    match call.function.as_str() {
        "run" => started(project, compared, call, 3, &needed),
        "spawn" => started(project, compared, call, 4, &needed),
        "pad" => always("gamepad"),
        "stream.push" => always("stream"),
        "stream.open" => at(1).map(|table| opened(project, table, &here, &needed)).unwrap_or_default(),
        "canvas.save" => vec![needed(Need::Command("files.write".to_owned()), &here)],
        // The bytes of a picture, given instead of a path, need nothing.
        "canvas.load" => {
            let read = given(1).into_iter().take(1);
            read.map(|one| needed(Need::Service("files".to_owned()), &one)).collect()
        }
        "sys.call" => {
            let names = given(0);
            let told = if names.iter().any(|one| one.text == "say") { given(1) } else { Vec::new() };
            let told = told.iter().map(|one| needed(Need::Scene(one.text.clone()), one));
            let is_guarded = |name: &str| name != "say" && name != "image.data" && !name.starts_with("terminal.");
            let commanded = names.iter().filter(|one| is_guarded(&one.text));
            commanded.map(|one| needed(Need::Command(one.text.clone()), one)).chain(told).collect()
        }
        "sys.watch" | "sys.ask" => {
            let is_asked = call.function == "sys.ask";
            let is_free = |name: &str| is_asked && (name == "live values" || name.starts_with("terminal."));
            let names = given(0).into_iter().filter(|one| !is_free(&one.text));
            names.map(|one| needed(Need::Service(one.text.clone()), &one)).collect()
        }
        "emit" | "on" | "require" | "focus" | "held" => Vec::new(),
        // `sound` and `microphone`: the table has the name of the service.
        function => always(function.split('.').next().unwrap_or(function)),
    }
}

/// What `run` or `spawn` needs: the program, and the variables of the table given at `options`.
fn started(
    project: &Project<'_, '_>,
    compared: &BTreeSet<&str>,
    call: &Called,
    options: usize,
    needed: &impl Fn(Need, &Named) -> Needed,
) -> Vec<Needed> {
    let Some(&program) = call.items.first() else { return Vec::new() };
    let programs = texts(project, program);
    // Several programs come with arguments of their own.
    let is_compared = programs.len() == 1 && programs.iter().all(|one| compared.contains(one.text.as_str()));
    let given = if is_compared { arguments(project, call.items.get(1)) } else { None };
    let mut found: Vec<Needed> =
        programs.iter().map(|one| needed(Need::Program(one.text.clone(), given.clone()), one)).collect();
    let tables = call.items.get(options).map(|&place| field(project, place, "env")).unwrap_or_default();
    for table in tables.into_iter().flat_map(|place| project.known_tables(place).unwrap_or_default()) {
        for entry in project.entries(table) {
            let Key::Name(name) = entry.key else { continue };
            let Some(code) = project.code(entry.place.file) else { continue };
            let line = code.line(entry.place.from);
            let one = Named { file: entry.place.file, line, text: name.to_owned(), is_sure: true };
            found.push(needed(Need::Variable(name.to_owned()), &one));
        }
    }
    found
}

/// What `stream.open` needs for what the table at `table` asks.
fn opened(
    project: &Project<'_, '_>,
    table: Place,
    here: &Named,
    needed: &impl Fn(Need, &Named) -> Needed,
) -> Vec<Needed> {
    if project.known_tables(table).is_none() {
        return Vec::new();
    }
    let source = ["camera", "screen"].into_iter().find(|name| !field(project, table, name).is_empty());
    let mut found = vec![needed(Need::Service(source.unwrap_or("stream").to_owned()), here)];
    for host in field(project, table, "connect").into_iter().flat_map(|place| texts(project, place)) {
        found.push(needed(Need::Host(host.text.clone()), &host));
    }
    for command in field(project, table, "spawn") {
        let lists = project.lists(command).unwrap_or_default();
        let is_only = lists.len() == 1;
        for list in lists {
            let Some((&program, rest)) = list.items.split_first() else { continue };
            // What is added later, or another list, gives other arguments.
            let is_whole = is_only && list.later == Later::Nothing;
            let given: Option<Vec<_>> = is_whole.then(|| rest.iter().map(|&item| only_text(project, item)).collect());
            for one in texts(project, program) {
                found.push(needed(Need::Program(one.text.clone(), given.clone()), &one));
            }
        }
    }
    found
}
