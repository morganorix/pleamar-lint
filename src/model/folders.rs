//! What the folders of a project tell of its order: names written alike or not, and whether the pieces
//! of a folder match its place. Nothing is declared: the names are those of the files, the pieces and
//! the calls those of the [`Construction`].

use crate::core::path::{extension, parent_folder};
use crate::model::structure::{Construction, UnitKind};
use std::collections::{BTreeMap, BTreeSet};

/// The names of folders and files used when the project has none. Nothing else writes them.
pub(in crate::model) mod default_name {
    pub const THEME: &str = "theme";
    pub const COMPONENTS: &str = "components";
    pub const WIDGETS: &str = "widgets";
    pub const PAGES: &str = "pages";
    /// The other name of a folder of pages.
    pub const PAGE: &str = "page";
}

/// Whether the last folder of `folder` is named `name`, whatever the case.
pub(in crate::model) fn is_folder_named(folder: &str, name: &str) -> bool {
    folder.trim_end_matches('/').rsplit('/').next().is_some_and(|last| last.eq_ignore_ascii_case(name))
}

/// How a name is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Writing {
    /// `sound`: goes with every other way but `PascalCase`.
    Word,
    /// `sound-card`.
    Hyphens,
    /// `sound_card`.
    Underscores,
    /// `soundCard`.
    Camel,
    /// `SoundCard`.
    Pascal,
}

impl Writing {
    /// The way in words.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::Word => "in lowercase",
            Self::Hyphens => "with hyphens",
            Self::Underscores => "with underscores",
            Self::Camel => "in camelCase",
            Self::Pascal => "in PascalCase",
        }
    }

    /// The way `name` is written, without its extension; `None` when it tells nothing: capitals only
    /// (`README`), a language code (`pt_br`), a mix of ways.
    fn of(name: &str) -> Option<Self> {
        let name = name.trim_start_matches('_');
        if is_language_code(name) || !name.chars().all(|one| one.is_alphanumeric() || matches!(one, '-' | '_')) {
            return None;
        }
        let has_capital = name.contains(char::is_uppercase);
        match (name.contains('-'), name.contains('_')) {
            (true, false) if !has_capital => Some(Self::Hyphens),
            (false, true) if !has_capital => Some(Self::Underscores),
            (false, false) if !name.contains(char::is_lowercase) => None,
            (false, false) if !has_capital => Some(Self::Word),
            (false, false) if name.starts_with(char::is_uppercase) => Some(Self::Pascal),
            (false, false) => Some(Self::Camel),
            _ => None,
        }
    }
}

/// Whether `name` is a language and its region: `pt_br`, `en-US`.
fn is_language_code(name: &str) -> bool {
    let is_letters = |text: &str| text.bytes().all(|byte| byte.is_ascii_alphabetic());
    name.split_once(['-', '_']).is_some_and(|(language, region)| {
        matches!(language.len(), 2 | 3) && region.len() == 2 && is_letters(language) && is_letters(region)
    })
}

/// What sort of neighbours are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Siblings {
    /// The folders that hold scenes or logic.
    Folders,
    /// The `.plm` files.
    Scenes,
    /// The `.luau` files.
    Logic,
}

impl Siblings {
    /// The sort in words.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::Folders => "folders",
            Self::Scenes => "`.plm` files",
            Self::Logic => "`.luau` files",
        }
    }
}

/// What is wrong in a folder. A folder is told from the root of the project, `""` for the root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderFault {
    /// Names that differ only by their case.
    SameButCase {
        /// The folder that holds them.
        folder: String,
        /// The names, files and folders.
        names: Vec<String>,
    },
    /// Neighbours written in several ways.
    MixedWriting {
        /// The folder that holds them.
        folder: String,
        /// What they are.
        siblings: Siblings,
        /// Each way and its names, the most used first.
        ways: Vec<(Writing, Vec<String>)>,
    },
}

/// What is worth knowing of a folder, without being wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderNote {
    /// A scene beside components that other folders use.
    SeveralRoles {
        /// The folder.
        folder: String,
        /// The scenes.
        scenes: Vec<String>,
        /// The components called from another folder.
        lent: Vec<String>,
    },
    /// Components used by several folders, each kept among pieces that serve only their own folder.
    Scattered(Vec<(String, Vec<String>)>),
    /// A folder of pages that mostly holds components used by several folders.
    LendingPages {
        /// The folder.
        folder: String,
        /// The components called from two other folders or more.
        common: Vec<String>,
        /// How many pieces it holds.
        pieces: usize,
    },
    /// A folder named for shared pieces, whose components serve no other folder.
    KeptToItself {
        /// The folder.
        folder: String,
        /// The components called in their own folder only.
        own: Vec<String>,
    },
}

/// What the folders of a project tell.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderReview {
    /// What is wrong, by folder.
    pub faults: Vec<FolderFault>,
    /// What is only worth knowing, by folder.
    pub notes: Vec<FolderNote>,
}

/// What each folder directly holds, by name.
type Children<'path> = BTreeMap<&'path str, BTreeSet<&'path str>>;

/// Adds `path` and each folder above it to the children of their own folder; `file` gets the file.
fn add<'path>(path: &'path str, folders: &mut Children<'path>, file: &mut Children<'path>) {
    let name_of = |path: &'path str| path.rsplit('/').next().unwrap_or(path);
    file.entry(parent_folder(path)).or_default().insert(name_of(path));
    let mut folder = parent_folder(path);
    while !folder.is_empty() {
        let is_new = folders.entry(parent_folder(folder)).or_default().insert(name_of(folder));
        if !is_new {
            break;
        }
        folder = parent_folder(folder);
    }
}

/// The names of one folder that differ only by their case.
fn same_but_case(files: &[String]) -> impl Iterator<Item = FolderFault> {
    let mut children = Children::new();
    let mut folders = Children::new();
    for path in files {
        add(path, &mut folders, &mut children);
    }
    for (folder, names) in folders {
        children.entry(folder).or_default().extend(names);
    }
    children.into_iter().flat_map(|(folder, names)| {
        let mut alike: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for name in names {
            alike.entry(name.to_lowercase()).or_default().push(name.to_owned());
        }
        let folder = folder.to_owned();
        let several = alike.into_values().filter(|names| names.len() > 1);
        several.map(move |names| FolderFault::SameButCase { folder: folder.clone(), names })
    })
}

/// The ways `names` are written, when they do not go together.
fn ways(names: &BTreeSet<&str>) -> Option<Vec<(Writing, Vec<String>)>> {
    let mut ways: BTreeMap<Writing, Vec<String>> = BTreeMap::new();
    for name in names {
        let stem = name.trim_start_matches('.').split('.').next().unwrap_or(name);
        if let Some(way) = Writing::of(stem) {
            ways.entry(way).or_default().push((*name).to_owned());
        }
    }
    // A plain word is written alike in all the ways but `PascalCase`: it only counts against that one.
    if ways.keys().any(|way| !matches!(way, Writing::Word | Writing::Pascal)) {
        ways.remove(&Writing::Word);
    }
    let mut ways: Vec<_> = ways.into_iter().collect();
    ways.sort_by_key(|(way, names)| (std::cmp::Reverse(names.len()), *way));
    (ways.len() > 1).then_some(ways)
}

/// The neighbours that are not written alike, among the folders that hold scenes or logic and these files.
fn mixed_writing(files: &[String], map: &Construction) -> impl Iterator<Item = FolderFault> {
    let mut folders = Children::new();
    let mut scenes = Children::new();
    let mut logic = Children::new();
    let is_hidden = |path: &str| path.split('/').any(|part| part.starts_with('.'));
    for path in files.iter().filter(|path| map.is_judged(path) && !is_hidden(path)) {
        match extension(path) {
            Some("plm") => add(path, &mut folders, &mut scenes),
            Some("luau") => add(path, &mut folders, &mut logic),
            _ => {}
        }
    }
    [(Siblings::Folders, folders), (Siblings::Scenes, scenes), (Siblings::Logic, logic)].into_iter().flat_map(
        |(siblings, children)| {
            children.into_iter().filter_map(move |(folder, names)| {
                ways(&names).map(|ways| FolderFault::MixedWriting { folder: folder.to_owned(), siblings, ways })
            })
        },
    )
}

/// The pieces that a folder directly holds, by what they serve.
#[derive(Default)]
struct Held {
    scenes: Vec<String>,
    /// The components called from another folder.
    lent: Vec<String>,
    /// Those called from two other folders or more.
    common: Vec<String>,
    /// The components called in their own folder only.
    own: Vec<String>,
    /// Everything but the scenes.
    pieces: usize,
}

/// The folders of the files that call each unit, by its number.
pub(in crate::model) fn calling_folders(map: &Construction) -> BTreeMap<usize, BTreeSet<&str>> {
    let mut callers: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
    for call in map.calls.iter().filter(|call| !call.is_ambiguous && map.is_judged(&call.path)) {
        if let Some(unit) = call.unit {
            callers.entry(unit).or_default().insert(parent_folder(&call.path));
        }
    }
    callers
}

/// What each folder holds.
fn held(map: &Construction) -> BTreeMap<&str, Held> {
    let callers = calling_folders(map);
    let mut held: BTreeMap<&str, Held> = BTreeMap::new();
    for (number, unit) in map.units.iter().enumerate().filter(|(_, unit)| map.is_judged(&unit.path)) {
        let folder = parent_folder(&unit.path);
        let here = held.entry(folder).or_default();
        match unit.kind {
            UnitKind::Scene => here.scenes.push(unit.name.clone()),
            UnitKind::Part { .. } => here.pieces += 1,
            UnitKind::Component(_) => {
                here.pieces += 1;
                let Some(callers) = callers.get(&number) else { continue };
                match callers.iter().filter(|&&caller| caller != folder).count() {
                    0 => here.own.push(unit.name.clone()),
                    others => {
                        here.lent.push(unit.name.clone());
                        if others > 1 {
                            here.common.push(unit.name.clone());
                        }
                    }
                }
            }
        }
    }
    held
}

/// What is worth knowing of the folders.
fn notes(map: &Construction) -> Vec<FolderNote> {
    let mut notes = Vec::new();
    let mut scattered = Vec::new();
    for (folder, Held { scenes, lent, common, own, pieces }) in held(map) {
        let is_named = |names: &[&str]| names.iter().any(|name| is_folder_named(folder, name));
        let mostly_lends = lent.len() * 2 >= pieces;
        let folder = folder.to_owned();
        // A page is always called from elsewhere: it is lent when several folders call it.
        let are_pages_lent = common.len() * 2 > pieces && is_named(&[default_name::PAGES, default_name::PAGE]);
        if !common.is_empty() && !mostly_lends {
            scattered.push((folder.clone(), common.clone()));
        }
        if !scenes.is_empty() && !lent.is_empty() {
            notes.push(FolderNote::SeveralRoles { folder, scenes, lent });
        } else if are_pages_lent {
            notes.push(FolderNote::LendingPages { folder, common, pieces });
        } else if lent.is_empty()
            && !own.is_empty()
            && is_named(&[default_name::THEME, default_name::COMPONENTS, default_name::WIDGETS])
        {
            notes.push(FolderNote::KeptToItself { folder, own });
        }
    }
    if scattered.len() > 1 {
        notes.push(FolderNote::Scattered(scattered));
    }
    notes
}

/// What the folders of a project of these `files` tell. No note when the configuration ignores a file
/// that a scene reaches: calls would be missing.
#[must_use]
pub fn folder_review(files: &[String], map: &Construction) -> FolderReview {
    FolderReview {
        faults: same_but_case(files).chain(mixed_writing(files, map)).collect(),
        notes: if map.is_skewed { Vec::new() } else { notes(map) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_written_in_one_way_or_tells_nothing() {
        let expected = [
            ("sound", Some(Writing::Word)),
            ("sound2", Some(Writing::Word)),
            ("sound-card", Some(Writing::Hyphens)),
            ("_sound_card", Some(Writing::Underscores)),
            ("soundCard", Some(Writing::Camel)),
            ("SoundCard", Some(Writing::Pascal)),
            ("Sound", Some(Writing::Pascal)),
            ("README", None),
            ("pt_br", None),
            ("en-US", None),
            ("Sound-Card", None),
            ("a-b_c", None),
            ("sound card", None),
            ("2", None),
            ("", None),
        ];
        for (name, way) in expected {
            assert_eq!(Writing::of(name), way, "{name}");
        }
    }
}
