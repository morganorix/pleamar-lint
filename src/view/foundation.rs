//! What `--structure` says of the foundation of the project, as text and as JSON: the verdict, what
//! is blamed, and what to aim at when it is to rebuild.

use crate::core::list::first_of;
use crate::core::quote::quoted;
use crate::model::instruction::{
    Aim, CallOrder, Cause, Displaced, FirstStep, Foundation, Goal, Reproach, Stage, StageRole, Verdict,
};
use crate::model::practices::{
    CALLS_GO_DOWN, GENERIC_TO_SPECIFIC, NAMED_VALUES, NO_CYCLE, Practice, SAME_CASE_NAMES, WRITTEN_ONCE,
};
use crate::view::common::{cited, counted, json_list, json_place, json_strings};

/// How many names a line gives; the JSON gives them all.
const SHOWN: usize = 5;

/// The verdicts in words.
const VERDICT_WORDS: &str = "  (to rebuild: something is missing or contradicts itself, and what is built on it will have to be made again; to improve: it is there and the code goes round it; sound: none of this; to check: a file that is missing, generated or ignored may change it)";

/// The practice that `cause` goes against.
const fn practice(cause: &Cause) -> Practice {
    match cause {
        Cause::Unnamed(_) | Cause::PassedOver(_) => NAMED_VALUES,
        Cause::NoComponent | Cause::Redrawn => WRITTEN_ONCE,
        Cause::Circle(_) => NO_CYCLE,
        Cause::NoDirection(_) => CALLS_GO_DOWN,
    }
}

/// The word for `cause` in JSON.
const fn kind(cause: &Cause) -> &'static str {
    match cause {
        Cause::Unnamed(_) => "unnamed-values",
        Cause::NoComponent => "no-generic-component",
        Cause::Circle(_) => "circle",
        Cause::NoDirection(_) => "no-direction",
        Cause::PassedOver(_) => "names-passed-over",
        Cause::Redrawn => "components-passed-over",
    }
}

fn reproach_line(reproach: &Reproach) -> String {
    let Reproach { cause, repeated, lines, scenes } = reproach;
    let drawings = || format!("{} on {}", counted(*repeated, "repeated drawing"), counted(*lines, "line"));
    let values =
        |sort: &str| format!("{} on {}", counted(*repeated, &format!("repeated {sort}")), counted(*lines, "line"));
    let said = match cause {
        Cause::Unnamed(sort) => format!("{}, and no {} has a name", values(sort.name()), sort.name()),
        Cause::NoComponent => format!("{}, and no generic component exists", drawings()),
        Cause::Circle(found) => {
            format!("folders call each other in a circle: {}", found.round(|stage| format!("`{stage}/`")))
        }
        Cause::NoDirection(pair) => format!(
            "`{}/` and `{}/` call each other (links: {} and {})",
            pair.upper, pair.lower, pair.forward, pair.backward
        ),
        Cause::PassedOver(sort) => format!("{}, beside the names that exist", values(sort.name())),
        Cause::Redrawn => format!("{}, beside the generic components that exist", drawings()),
    };
    let of_scenes = format!("{} ({})", counted(scenes.len(), "scene"), first_of(scenes, SHOWN));
    format!("  {}: {said}; {of_scenes}; practice {}", cause.verdict().name(), practice(cause).id)
}

fn aim(aim: &Aim) -> String {
    format!("`{}`{}", aim.path, if aim.is_new { " (new)" } else { "" })
}

fn stage_lines(stage: &Stage, lines: &mut Vec<String>) {
    let Stage { role, aims, pieces } = stage;
    let named: Vec<String> = aims.iter().map(aim).collect();
    let stay = if *role == StageRole::Pages { ", where they are" } else { "" };
    lines.push(format!("    {}{stay}: {}", role.words(), first_of(&named, SHOWN)));
    let mut homes: Vec<&str> = pieces.iter().map(|piece| piece.to.as_str()).collect();
    homes.dedup();
    for home in homes {
        let there = pieces.iter().filter(|piece| piece.to == home);
        let there: Vec<String> =
            there.map(|Displaced { name, path, line, .. }| format!("{name} ({path}:{line})")).collect();
        lines.push(format!("      to put in `{home}`: {}", first_of(&there, SHOWN)));
    }
}

fn goal_lines(goal: &Goal, lines: &mut Vec<String>) {
    let Goal { calls, stages, step } = goal;
    let calls = match calls {
        CallOrder::Nothing => "no folder calls another, so the calls give no order",
        CallOrder::Contradicted => "the calls between folders contradict each other, so they give no order",
        CallOrder::OneWay => {
            "the calls between folders go one way (see `layers`), which does not make that order right"
        }
    };
    lines.push(format!(
        "  what to aim at, from the bottom up: a proposal, in the order of {}; {calls}",
        GENERIC_TO_SPECIFIC.id
    ));
    for stage in stages {
        stage_lines(stage, lines);
    }
    lines.push(match step {
        Some(FirstStep::Values) => "  first: step 1 below, and nothing else; then run again".to_owned(),
        Some(FirstStep::Components) => "  first: step 2 below, and nothing else; then run again".to_owned(),
        Some(FirstStep::Calls(sites)) => {
            let sites: Vec<String> = sites.iter().map(|site| format!("{}:{}", site.path, site.line)).collect();
            format!(
                "  first: undo the calls that go back up ({}), and nothing else: put what both folders use in the more generic one, or in a folder below both; then run again",
                first_of(&sites, SHOWN)
            )
        }
        None => "  first: check what is `to check` below; then run again".to_owned(),
    });
}

/// The lines about the foundation: the verdict, what is blamed, what to aim at.
pub(super) fn foundation_lines(foundation: &Foundation) -> Vec<String> {
    let Foundation { verdict, scenes, reproaches, has_folder_faults, unread, goal } = foundation;
    let counts: Vec<String> =
        Verdict::ALL.iter().map(|one| format!("{} {}", foundation.count(*one), one.name())).collect();
    let mut lines = vec![
        format!("foundation: {} ({}: {})", verdict.name(), counted(scenes.len(), "main scene"), counts.join(", ")),
        VERDICT_WORDS.to_owned(),
    ];
    lines.extend(reproaches.iter().map(reproach_line));
    if *has_folder_faults {
        let practice = SAME_CASE_NAMES.id;
        lines.push(format!("  to improve: names of folders or files (see `folders`); practice {practice}"));
    }
    if !unread.is_empty() {
        let unread: Vec<String> = unread.iter().cloned().collect();
        lines.push(format!("  to check: missing, generated or ignored: {}", first_of(&unread, SHOWN)));
    }
    if let Some(goal) = goal {
        goal_lines(goal, &mut lines);
    }
    let mut practices: Vec<Practice> = Vec::new();
    let blamed = reproaches.iter().map(|one| practice(&one.cause));
    let others = [(*has_folder_faults, SAME_CASE_NAMES), (goal.is_some(), GENERIC_TO_SPECIFIC)];
    for one in blamed.chain(others.into_iter().filter_map(|(is_met, one)| is_met.then_some(one))) {
        if practices.iter().all(|other| other.id != one.id) {
            practices.push(one);
        }
    }
    if !practices.is_empty() {
        let named: Vec<String> = practices.iter().map(cited).collect();
        lines.push(format!("  reference: {}", named.join("; ")));
    }
    lines
}

fn reproach(reproach: &Reproach) -> String {
    let Reproach { cause, repeated, lines, scenes } = reproach;
    let of_the_cause = match cause {
        Cause::Unnamed(sort) | Cause::PassedOver(sort) => format!(",\"sort\":{}", quoted(sort.name())),
        Cause::Circle(found) => format!(",\"folders\":{}", json_strings(&found.stages)),
        Cause::NoDirection(pair) => format!(",\"folders\":{}", json_strings([&pair.upper, &pair.lower])),
        Cause::NoComponent | Cause::Redrawn => String::new(),
    };
    format!(
        "{{\"kind\":{},\"verdict\":{}{of_the_cause},\"repeated\":{repeated},\"lines\":{lines},\"scenes\":{},\"practice\":{}}}",
        quoted(kind(cause)),
        quoted(cause.verdict().name()),
        json_strings(scenes),
        quoted(practice(cause).id)
    )
}

fn stage(stage: &Stage) -> String {
    let Stage { role, aims, pieces } = stage;
    let aims = aims.iter().map(|aim| format!("{{\"path\":{},\"new\":{}}}", quoted(&aim.path), aim.is_new));
    let pieces = pieces.iter().map(|piece| {
        let place = json_place(&piece.path, piece.line);
        format!("{{\"name\":{},{place},\"to\":{}}}", quoted(&piece.name), quoted(&piece.to))
    });
    format!("{{\"role\":{},\"places\":{},\"pieces\":{}}}", quoted(role.words()), json_list(aims), json_list(pieces))
}

fn target(goal: &Goal) -> String {
    let calls = match goal.calls {
        CallOrder::Nothing => "none",
        CallOrder::Contradicted => "contradicted",
        CallOrder::OneWay => "one way",
    };
    let first = match &goal.step {
        Some(FirstStep::Values) => "{\"step\":1,\"calls\":[]}".to_owned(),
        Some(FirstStep::Components) => "{\"step\":2,\"calls\":[]}".to_owned(),
        Some(FirstStep::Calls(sites)) => {
            let sites = sites.iter().map(|site| format!("{{{}}}", json_place(&site.path, site.line)));
            format!("{{\"step\":null,\"calls\":{}}}", json_list(sites))
        }
        None => "null".to_owned(),
    };
    format!(
        "{{\"practice\":{},\"calls\":{},\"stages\":{},\"first\":{first}}}",
        quoted(GENERIC_TO_SPECIFIC.id),
        quoted(calls),
        json_list(goal.stages.iter().map(stage))
    )
}

/// The same as one object: every name is in it.
pub(super) fn foundation_json(foundation: &Foundation) -> String {
    let Foundation { verdict, scenes, reproaches, has_folder_faults, unread, goal } = foundation;
    let scenes = scenes.iter().map(|scene| {
        format!(
            "{{\"name\":{},\"path\":{},\"verdict\":{}}}",
            quoted(&scene.name),
            quoted(&scene.path),
            quoted(scene.verdict.name())
        )
    });
    format!(
        "{{\"verdict\":{},\"scenes\":{},\"reproaches\":{},\"folder_faults\":{has_folder_faults},\"to_check\":{},\"target\":{}}}",
        quoted(verdict.name()),
        json_list(scenes),
        json_list(reproaches.iter().map(reproach)),
        json_strings(unread),
        goal.as_ref().map_or_else(|| "null".to_owned(), target)
    )
}
