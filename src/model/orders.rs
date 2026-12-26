//! The order of the folders as a project writes it in its configuration, with `layer-call`: read
//! as options, and read again with its lines. What the calls do against it is in `model::layers`.

use crate::core::path::{extension, parent_folder};
use crate::model::finding::Finding;
use crate::model::source::line_of;
use serde::Deserialize;
use std::collections::BTreeSet;
use toml::de::{DeTable, DeValue};

/// The order of the stages of one folder, as written in the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    /// The common folder, from the root of the project, `""` being the root.
    pub folder: String,
    /// The names of the stages from the bottom up; those of one rank are together.
    pub ranks: Vec<Vec<String>>,
    /// Those that are not made yet.
    pub planned: BTreeSet<String>,
}

impl Order {
    /// The path of the stage `name` of this folder.
    #[must_use]
    pub fn path_of(&self, name: &str) -> String {
        if self.folder.is_empty() { name.to_owned() } else { format!("{}/{name}", self.folder) }
    }
}

/// What the configuration says of the order of the folders.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layering {
    /// The written orders.
    pub orders: Vec<Order>,
    /// The name of a rule that orders the folders, when the configuration has one.
    pub rule: Option<String>,
    /// Whether that rule is turned off.
    pub is_disabled: bool,
}

/// One `[[rules.<name>.options.orders]]` table.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::model) struct OrderOption {
    folder: String,
    stages: Vec<toml::Value>,
    #[serde(default)]
    planned: Vec<String>,
}

/// The order of `option`, or why it is refused.
fn order_of(option: OrderOption) -> Result<Order, String> {
    let OrderOption { folder, stages, planned } = option;
    let refused = |what: &str| format!("option `orders`, folder `{folder}`: {what}");
    let is_plain = |name: &str| !matches!(name, "" | "." | "..") && !name.contains('\\');
    if !folder.is_empty() && !folder.split('/').all(is_plain) {
        return Err(refused(
            "write it from the root of the project, such as `src/view`, without `.`, `..` nor a `/` at either end; the \
             root itself is an empty text",
        ));
    }
    let mut named = BTreeSet::new();
    let mut ranks = Vec::new();
    for rank in stages {
        let written = match rank {
            toml::Value::Array(several) => several,
            one => vec![one],
        };
        if written.is_empty() {
            return Err(refused("empty rank"));
        }
        let mut found = Vec::new();
        for name in written {
            let toml::Value::String(name) = name else {
                return Err(refused("`stages` holds names and lists of names"));
            };
            if name.is_empty() {
                return Err(refused("empty stage name"));
            }
            if name.contains('/') {
                return Err(refused(&format!("stage `{name}` holds a `/`: a stage is a direct subfolder")));
            }
            if !is_plain(&name) {
                return Err(refused(&format!("stage `{name}` is not the name of a folder")));
            }
            if !named.insert(name.clone()) {
                return Err(refused(&format!("stage `{name}` is named twice")));
            }
            found.push(name);
        }
        ranks.push(found);
    }
    if ranks.len() < 2 {
        return Err(refused("`stages` needs two ranks or more"));
    }
    if let Some(name) = planned.iter().find(|name| !named.contains(*name)) {
        return Err(refused(&format!("`{name}` is in `planned` and not in `stages`")));
    }
    Ok(Order { folder, ranks, planned: planned.into_iter().collect() })
}

/// The orders of `options`, two for one folder being refused.
pub(in crate::model) fn orders_of(options: Vec<OrderOption>) -> Result<Vec<Order>, String> {
    let mut orders: Vec<Order> = Vec::new();
    for option in options {
        let order = order_of(option)?;
        if orders.iter().any(|one| one.folder == order.folder) {
            return Err(format!("option `orders`: two orders for folder `{}`", order.folder));
        }
        orders.push(order);
    }
    Ok(orders)
}

/// One written order, with the lines of the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenOrder {
    /// The order.
    pub order: Order,
    /// The line of `folder`.
    pub folder_line: usize,
    /// Each stage with its line, from the bottom up.
    pub stages: Vec<(String, usize)>,
    /// Each stage of `planned` with its line.
    pub planned: Vec<(String, usize)>,
}

/// One rule that orders the folders, as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenOrders {
    /// The key of its table.
    pub name: String,
    /// Whether it is not turned off.
    pub is_enabled: bool,
    /// Its orders, those that are refused left out.
    pub orders: Vec<WrittenOrder>,
}

impl WrittenOrders {
    /// The line that names the stage `path`, given from the root of the project; that of its folder when no
    /// order names it.
    fn line_of(&self, path: &str) -> Option<usize> {
        let mut stages = self.orders.iter().flat_map(|one| one.stages.iter().map(|stage| (&one.order, stage)));
        let named = stages.find(|(order, (name, _))| order.path_of(name) == path).map(|(_, (_, line))| *line);
        let folder = || self.orders.iter().find(|one| one.order.folder == parent_folder(path));
        named.or_else(|| folder().map(|one| one.folder_line))
    }
}

/// What a rule says of its settings, a question or a fault (`asked`), at the line that names its stage in the
/// configuration `text`, told as `path`. `written` holds the orders of `text`.
#[must_use]
pub fn placed(asked: Finding, written: &[WrittenOrders], path: &str, text: &str) -> Finding {
    let rule = written.iter().find(|rule| rule.name == asked.rule);
    let line = rule.and_then(|rule| rule.line_of(&asked.source)).unwrap_or(1);
    let source = text.lines().nth(line.saturating_sub(1)).unwrap_or_default().trim().to_owned();
    Finding { path: path.to_owned(), line, source, ..asked }
}

type Value<'text> = toml::Spanned<DeValue<'text>>;

fn entry<'value, 'text>(value: &'value Value<'text>, key: &str) -> Option<&'value Value<'text>> {
    let DeValue::Table(table) = value.get_ref() else { return None };
    table.iter().find(|(found, _)| found.get_ref() == key).map(|(_, value)| value)
}

fn items<'value, 'text>(value: &'value Value<'text>) -> Vec<&'value Value<'text>> {
    match value.get_ref() {
        DeValue::Array(all) => all.iter().collect(),
        _ => vec![value],
    }
}

fn text_of<'value>(value: &'value Value<'_>) -> Option<&'value str> {
    match value.get_ref() {
        DeValue::String(one) => Some(one.as_ref()),
        _ => None,
    }
}

/// The order of one table of `orders` in the configuration `text`.
fn written_order(text: &str, value: &Value<'_>) -> Option<WrittenOrder> {
    let line = |value: &Value<'_>| line_of(text, value.span().start);
    let named = |one: &Value<'_>| Some((text_of(one)?.to_owned(), line(one)));
    let folder = entry(value, "folder")?;
    let ranks: Vec<Vec<(String, usize)>> = items(entry(value, "stages")?)
        .into_iter()
        .map(|rank| items(rank).into_iter().map(named).collect())
        .collect::<Option<_>>()?;
    let planned: Vec<(String, usize)> =
        entry(value, "planned").into_iter().flat_map(items).map(named).collect::<Option<_>>()?;
    let as_option =
        |rank: &Vec<(String, usize)>| rank.iter().map(|(name, _)| toml::Value::from(name.as_str())).collect();
    let option = OrderOption {
        folder: text_of(folder)?.to_owned(),
        stages: ranks.iter().map(|rank| toml::Value::Array(as_option(rank))).collect(),
        planned: planned.iter().map(|(name, _)| name.clone()).collect(),
    };
    let order = order_of(option).ok()?;
    Some(WrittenOrder { order, folder_line: line(folder), stages: ranks.into_iter().flatten().collect(), planned })
}

/// The rules of `kind` of the configuration `text`, with their orders, by name.
#[must_use]
pub fn written_orders(text: &str, kind: &str) -> Vec<WrittenOrders> {
    let mut found = Vec::new();
    let Ok(document) = DeTable::parse(text) else { return found };
    let rules = document.get_ref().iter().filter(|(key, _)| key.get_ref() == "rules");
    let tables = rules.filter_map(|(_, value)| match value.get_ref() {
        DeValue::Table(rules) => Some(rules),
        _ => None,
    });
    for (name, rule) in tables.flat_map(|rules| rules.iter()) {
        if entry(rule, "kind").and_then(text_of).unwrap_or(name.get_ref()) != kind {
            continue;
        }
        let orders = entry(rule, "options").and_then(|options| entry(options, "orders"));
        found.push(WrittenOrders {
            name: name.get_ref().to_string(),
            is_enabled: !entry(rule, "enabled").is_some_and(|one| matches!(one.get_ref(), DeValue::Boolean(false))),
            orders: orders.into_iter().flat_map(items).filter_map(|one| written_order(text, one)).collect(),
        });
    }
    found.sort_by(|first, second| first.name.cmp(&second.name));
    found
}

/// Whether `folder` is made: it holds a scene or a Luau file. The empty one is the root.
pub(in crate::model) fn is_made(folder: &str, files: &[String]) -> bool {
    let mut read = files.iter().filter(|path| matches!(extension(path), Some("plm" | "luau")));
    read.any(|path| folder.is_empty() || path.strip_prefix(folder).is_some_and(|below| below.starts_with('/')))
}

/// What is wrong between `written` and the `files` of the project, each with its line and its
/// message: a folder or a stage that is not there and is not planned, a planned one that is there.
#[must_use]
pub fn misplaced(written: &WrittenOrder, files: &[String]) -> Vec<(usize, String)> {
    let is_there = |folder: &str| is_made(folder, files);
    let WrittenOrder { order, folder_line, stages, planned } = written;
    let missing = |what: &str, path: &str| {
        format!(
            "{what} `{path}` of a written order holds no `.plm` nor `.luau` file: was it renamed or mistyped? If it is not made yet, name it in `planned`"
        )
    };
    let is_planned = |name: &str| order.planned.contains(name);
    if !is_there(&order.folder) {
        let is_all_planned = stages.iter().all(|(name, _)| is_planned(name));
        return if is_all_planned { Vec::new() } else { vec![(*folder_line, missing("folder", &order.folder))] };
    }
    let absent = stages.iter().filter(|(name, _)| !is_planned(name)).filter_map(|(name, line)| {
        let path = order.path_of(name);
        (!is_there(&path)).then(|| (*line, missing("stage", &path)))
    });
    let made = planned.iter().filter_map(|(name, line)| {
        let path = order.path_of(name);
        is_there(&path).then(|| (*line, format!("stage `{path}` is made: remove it from `planned`")))
    });
    absent.chain(made).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_is_made_by_its_scenes_and_its_logic_only() {
        let files = ["v/a/notes.md", "v/b/b.plm", "v/c/deep/c.luau", "v/dd/d.plm"].map(str::to_owned);
        let made: Vec<&str> = ["v/a", "v/b", "v/c", "v/d", ""].into_iter().filter(|one| is_made(one, &files)).collect();
        assert_eq!(made, ["v/b", "v/c", ""]);
    }
}
