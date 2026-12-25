//! The common values of a project: the colours, durations and text sizes written three times or
//! more in the files a scene reaches, and whether names for them exist. Nothing is read here.

mod literals;
mod overrides;
mod visibility;

pub use literals::Sort;
pub(in crate::model) use literals::{says_generated, thousandths};
pub use overrides::{Local, Shadows};

use crate::core::plm::tokens;
use crate::model::drawings::{Drawn, drawn_by};
use crate::model::rule::Source;
use crate::model::rules::links::Links;
use crate::model::rules::scenes::statements;
use crate::model::structure::{Construction, SceneMap, UnitKind};
use literals::{Key, Literal, Written, is_neutral, written_by};
use std::collections::{BTreeMap, BTreeSet};

/// How many times a value is written to be a common value.
pub const COMMON: usize = 3;

/// What is to be done for a sort of values. The order is that of gravity: the last one wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Answer {
    /// Nothing repeated and nothing named.
    #[default]
    NotNeeded,
    /// Named, nothing repeated.
    Present,
    /// Names exist and code repeats values all the same.
    Bypassed,
    /// Values are repeated and nothing names any.
    Absent,
    /// A missing or generated file may change the answer.
    ToCheck,
}

impl Answer {
    /// Its words in the output.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::NotNeeded => "not needed",
            Self::Present => "present",
            Self::Bypassed => "bypassed",
            Self::Absent => "absent",
            Self::ToCheck => "to check",
        }
    }

    /// The answer of a scene: whether it repeats and whether something is there to use.
    pub(in crate::model) fn of_scene(is_repeated: bool, has_means: bool, unread: Unread) -> Self {
        let answer = match (is_repeated, has_means) {
            (true, true) => Self::Bypassed,
            (true, false) => Self::Absent,
            (false, true) => Self::Present,
            (false, false) => Self::NotNeeded,
        };
        let is_open = unread.has_missing && matches!(answer, Self::Absent | Self::NotNeeded);
        // An ignored file may also hold the repetition that `present` denies.
        let is_skewed = unread.has_ignored && answer != Self::Bypassed;
        if is_open || is_skewed || (unread.is_hidden && answer != Self::Bypassed) { Self::ToCheck } else { answer }
    }

    /// The answer of a project: the gravest of those that could be judged, `to check` only when
    /// none could.
    pub(in crate::model) fn of_project(answers: &[Self]) -> Self {
        if !answers.is_empty() && answers.iter().all(|answer| *answer == Self::ToCheck) {
            return Self::ToCheck;
        }
        gravest(answers.iter().copied().filter(|answer| *answer != Self::ToCheck))
    }
}

/// What a scene could not read.
#[derive(Debug, Clone, Copy)]
pub(in crate::model) struct Unread {
    /// A missing file may hold what is absent.
    pub has_missing: bool,
    /// Generated files may hold repetitions.
    pub is_hidden: bool,
    /// The configuration ignores a file that is reached.
    pub has_ignored: bool,
}

/// A place that writes a value.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// The file, from the root of the project.
    pub path: String,
    /// Its line.
    pub line: usize,
    /// The value as written there.
    pub written: String,
    /// The property or call that holds it.
    pub role: String,
    /// The component it is in.
    pub component: Option<String>,
}

/// A name that a `let` gives to a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    /// The name.
    pub name: String,
    /// The file that declares it.
    pub path: String,
    /// Its line.
    pub line: usize,
    /// Whether that file is a library.
    pub in_library: bool,
    /// Whether the scene's own file gives the name to another value.
    pub is_overridden: bool,
}

/// A value written often enough to be common.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Value {
    /// Its sort.
    pub sort: Sort,
    /// The value in one way of writing it.
    pub text: String,
    /// The same value as the files are read: what names are matched with.
    pub(in crate::model) key: Key,
    /// Where it is written.
    pub places: Vec<Place>,
    /// The name it already has.
    pub named: Option<Name>,
}

/// The judgement of one sort of values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortReport {
    /// The sort.
    pub sort: Sort,
    /// What is to be done.
    pub answer: Answer,
    /// The common values, the most repeated first.
    pub common: Vec<Value>,
    /// The names of this sort that exist.
    pub names: BTreeSet<String>,
}

impl SortReport {
    /// How many places write the common values.
    #[must_use]
    pub fn places(&self) -> usize {
        self.common.iter().map(|value| value.places.len()).sum()
    }
}

/// The judgement of one scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneReport {
    /// Its name.
    pub name: String,
    /// Its file.
    pub path: String,
    /// A test, an example or a prototype.
    pub aside: bool,
    /// One report for each sort.
    pub sorts: Vec<SortReport>,
    /// What it joins and that is not there.
    pub missing: Vec<String>,
    /// The files it reaches that the configuration ignores.
    pub ignored: Vec<String>,
    /// The generated files whose values could make a value common.
    pub generated: Vec<String>,
    /// Its duplicates and overrides.
    pub shadows: Shadows,
}

impl SceneReport {
    /// Whether some sort of its values cannot be judged.
    #[must_use]
    pub fn is_to_check(&self) -> bool {
        self.sorts.iter().any(|report| report.answer == Answer::ToCheck)
    }
}

/// A duration repeated where the language takes no name: only told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unnameable {
    /// The duration.
    pub text: String,
    /// How many times it is written.
    pub count: usize,
}

/// The judgement of a project: that of its main scenes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Judgement {
    /// Every scene, the main ones first.
    pub scenes: Vec<SceneReport>,
    /// One report for each sort, over the main scenes.
    pub sorts: Vec<SortReport>,
    /// The gravest answer of the sorts.
    pub answer: Answer,
    /// Durations that cannot be named, over the main scenes.
    pub unnameable: Vec<Unnameable>,
    /// Duplicates and overrides of the main scenes.
    pub shadows: Shadows,
}

/// What the files of a project write, under their paths.
pub(in crate::model) struct Files<'files> {
    pub by_path: BTreeMap<&'files str, Written>,
    /// The shapes and animations of each file, from the same reading.
    pub drawn: BTreeMap<&'files str, Drawn>,
    links: Links<'files>,
    /// The files that a `mount` brings.
    mounted: BTreeSet<String>,
}

/// The rank of a name that exists for a value written at `places`, the lowest first: seen by all
/// of them, then of a library, then declared in the file of one, then by file and line.
pub(in crate::model) fn name_rank(
    name: &Name,
    is_seen_by_all: bool,
    places: &[&str],
) -> (bool, bool, bool, String, usize) {
    let is_of_a_place = places.contains(&name.path.as_str());
    (!is_seen_by_all, !name.in_library, !is_of_a_place, name.path.clone(), name.line)
}

/// A value in one way of writing it.
pub(in crate::model) fn shown(sort: Sort, key: Key) -> String {
    let decimals = |thousandths: Key| match thousandths % 1000 {
        0 => (thousandths / 1000).to_string(),
        rest => format!("{}.{}", thousandths / 1000, format!("{rest:03}").trim_end_matches('0')),
    };
    match sort {
        Sort::Colour => {
            let full = format!("#{key:08x}");
            full.strip_suffix("ff").map_or_else(|| full.clone(), str::to_owned)
        }
        Sort::Duration => format!("{}ms", decimals(key)),
        Sort::TextSize => decimals(key),
    }
}

impl<'files> Files<'files> {
    pub(in crate::model) fn new(sources: &'files [Source<'files>], map: &Construction) -> Self {
        let components: BTreeSet<&str> = map
            .units
            .iter()
            .filter(|unit| matches!(unit.kind, UnitKind::Component(_)))
            .map(|unit| unit.name.as_str())
            .collect();
        let (mut by_path, mut drawn) = (BTreeMap::new(), BTreeMap::new());
        for source in sources {
            let cut = statements(&tokens(source.text));
            by_path.insert(source.path, written_by(source.text, &cut, &components));
            drawn.insert(source.path, drawn_by(&cut));
        }
        Self { by_path, drawn, links: Links::new(sources), mounted: map.mounted.clone() }
    }

    /// The files of `paths` with what they write.
    fn of<'files_of>(
        &'files_of self,
        paths: &'files_of [String],
    ) -> impl Iterator<Item = (&'files_of str, &'files_of Written)> {
        paths.iter().filter_map(|path| self.by_path.get_key_value(path.as_str())).map(|(path, found)| (*path, found))
    }

    /// The names of a scene, one for each value: that of a library before any other. An inventory,
    /// whoever sees each one.
    fn inventory(names: &[((Sort, Key), Name)]) -> BTreeMap<(Sort, Key), &Name> {
        let mut found: BTreeMap<(Sort, Key), &Name> = BTreeMap::new();
        for (value, name) in names {
            let held = found.entry(*value).or_insert(name);
            if name.in_library && !held.in_library {
                *held = name;
            }
        }
        found
    }

    /// The name to attach to a value written at `places`, among `names`: the best ranked of those
    /// that every place sees. A name the scene's own file gives to another value only serves places
    /// that are all in libraries.
    fn attached<'of>(
        &self,
        names: impl Iterator<Item = &'of ((Sort, Key), Name)>,
        value: (Sort, Key),
        places: &[&str],
        scenes: &[&SceneMap],
    ) -> Option<Name> {
        let all_in_libraries = places.iter().all(|path| self.by_path.get(path).is_some_and(|file| file.is_library));
        names
            .filter(|(of, name)| *of == value && (!name.is_overridden || all_in_libraries))
            .map(|(_, name)| name)
            .filter(|name| self.is_seen_by_all(&name.path, places.iter().copied(), scenes))
            .reduce(
                |best, name| if name_rank(name, true, places) < name_rank(best, true, places) { name } else { best },
            )
            .cloned()
    }

    /// Every name that the files of `paths` give to a value, in the scene of file `scene`.
    pub(in crate::model) fn every_name(&self, paths: &[String], scene: &str) -> Vec<((Sort, Key), Name)> {
        let own = self.by_path.get(scene);
        let read: BTreeSet<&str> =
            self.of(paths).flat_map(|(_, found)| found.sizes_read.iter().map(String::as_str)).collect();
        let mut names = Vec::new();
        for (path, found) in self.of(paths) {
            for named in &found.named {
                if named.sort == Sort::TextSize && !read.contains(named.name.as_str()) {
                    continue;
                }
                let is_overridden = path != scene
                    && own.is_some_and(|own| {
                        own.declared.get(&named.name).is_some_and(|value| *value != Some((named.sort, named.key)))
                    });
                let name = Name {
                    name: named.name.clone(),
                    path: path.to_owned(),
                    line: named.line,
                    in_library: found.is_library,
                    is_overridden,
                };
                names.push(((named.sort, named.key), name));
            }
        }
        names
    }

    /// The literals of the files of `paths`, by value; `generated` chooses the files.
    fn literals<'of>(
        &'of self,
        paths: &'of [String],
        generated: bool,
        nameable: bool,
    ) -> BTreeMap<(Sort, Key), Vec<(&'of str, &'of Literal)>> {
        let mut found: BTreeMap<(Sort, Key), Vec<(&str, &Literal)>> = BTreeMap::new();
        for (path, written) in self.of(paths).filter(|(_, written)| written.is_generated == generated) {
            let wanted = written
                .literals
                .iter()
                .filter(|literal| literal.nameable == nameable && !is_neutral(literal.sort, literal.key));
            for literal in wanted {
                found.entry((literal.sort, literal.key)).or_default().push((path, literal));
            }
        }
        found
    }

    /// The judgement of one scene.
    fn scene(&self, scene: &SceneMap, name: &str, path: &str) -> SceneReport {
        let names = self.every_name(&scene.files, path);
        let written = self.literals(&scene.files, false, true);
        let generated = self.literals(&scene.files, true, true);
        let mut involved = BTreeSet::new();
        let mut hidden = BTreeSet::new();
        for (value, places) in &generated {
            let others = written.get(value).map_or(0, Vec::len);
            if others < COMMON && others + places.len() >= COMMON {
                hidden.insert(value.0);
                involved.extend(places.iter().map(|(path, _)| (*path).to_owned()));
            }
        }
        let sorts = Sort::ALL
            .into_iter()
            .map(|sort| {
                let mut common: Vec<Value> = written
                    .iter()
                    .filter(|((of, _), places)| *of == sort && places.len() >= COMMON)
                    .map(|(&(_, key), places)| {
                        let paths: Vec<&str> = places.iter().map(|(path, _)| *path).collect();
                        let usable = self.attached(names.iter(), (sort, key), &paths, &[scene]);
                        value(sort, key, places, usable.as_ref())
                    })
                    .collect();
                sort_values(&mut common);
                let inventory = Self::inventory(&names);
                let of_sort = inventory.iter().filter(|((of, _), _)| *of == sort);
                let declared: BTreeSet<String> = of_sort.map(|(_, name)| name.name.clone()).collect();
                let answer = Answer::of_scene(
                    !common.is_empty(),
                    !declared.is_empty(),
                    Unread {
                        has_missing: !scene.missing.is_empty(),
                        is_hidden: hidden.contains(&sort),
                        has_ignored: !scene.ignored.is_empty(),
                    },
                );
                SortReport { sort, answer, common, names: declared }
            })
            .collect();
        SceneReport {
            name: name.to_owned(),
            path: path.to_owned(),
            aside: scene.aside,
            sorts,
            missing: scene.missing.clone(),
            ignored: scene.ignored.clone(),
            generated: involved.into_iter().collect(),
            shadows: self.shadows(&scene.files),
        }
    }

    /// Names the values of the project again: a name one scene attaches may be unseen by the places
    /// that another adds.
    fn name_merged(&self, sorts: &mut [SortReport], map: &Construction) {
        let scenes: Vec<&SceneMap> = map.scenes.iter().filter(|scene| !scene.aside).collect();
        let names: Vec<((Sort, Key), Name)> = scenes
            .iter()
            .filter_map(|scene| map.units.get(scene.scene).map(|unit| self.every_name(&scene.files, &unit.path)))
            .flatten()
            .collect();
        for value in sorts.iter_mut().flat_map(|report| &mut report.common) {
            let paths: Vec<&str> = value.places.iter().map(|place| place.path.as_str()).collect();
            value.named = self.attached(names.iter(), (value.sort, value.key), &paths, &scenes);
        }
    }

    /// Each literal of the files of `paths` written where a name can stand, by its value.
    pub(in crate::model) fn written_values(&self, paths: &[String]) -> Vec<(Sort, String)> {
        let found = self.literals(paths, false, true);
        let each = found.iter().flat_map(|(&(sort, key), places)| places.iter().map(move |_| (sort, shown(sort, key))));
        each.collect()
    }

    /// The durations written three times or more where no name can stand for them.
    fn unnameable(&self, paths: &[String]) -> Vec<Unnameable> {
        let written = self.literals(paths, false, false);
        let mut found: Vec<Unnameable> = written
            .iter()
            .filter(|((sort, _), places)| *sort == Sort::Duration && places.len() >= COMMON)
            .map(|(&(sort, key), places)| Unnameable { text: shown(sort, key), count: places.len() })
            .collect();
        found.sort_by(|first, second| second.count.cmp(&first.count).then_with(|| first.text.cmp(&second.text)));
        found
    }
}

/// The value written at `places`.
fn value(sort: Sort, key: Key, places: &[(&str, &Literal)], named: Option<&Name>) -> Value {
    let mut places: Vec<Place> = places
        .iter()
        .map(|(path, literal)| Place {
            path: (*path).to_owned(),
            line: literal.line,
            written: literal.written.clone(),
            role: literal.role.clone(),
            component: literal.component.clone(),
        })
        .collect();
    places.sort();
    Value { sort, text: shown(sort, key), key, places, named: named.cloned() }
}

/// The most repeated first.
fn sort_values(values: &mut [Value]) {
    values.sort_by(|first, second| {
        second
            .places
            .len()
            .cmp(&first.places.len())
            .then_with(|| (first.sort, &first.text).cmp(&(second.sort, &second.text)))
    });
}

/// The report of `sort` over several scenes: the gravest answer, the values of all, each place once.
/// A scene that cannot be judged for the sort is left out, unless no scene can.
fn merged(sort: Sort, scenes: &[&SceneReport]) -> SortReport {
    let all = || scenes.iter().flat_map(|scene| scene.sorts.iter().filter(|report| report.sort == sort));
    let is_judged = all().any(|report| report.answer != Answer::ToCheck);
    let reports = || all().filter(move |report| !is_judged || report.answer != Answer::ToCheck);
    let mut values: BTreeMap<&str, Value> = BTreeMap::new();
    for value in reports().flat_map(|report| &report.common) {
        let merged = values.entry(&value.text).or_insert_with(|| Value { places: Vec::new(), ..value.clone() });
        // Two scenes that reach a file find the same places in it: they are told once.
        let known: BTreeSet<String> = merged.places.iter().map(|place| place.path.clone()).collect();
        merged.places.extend(value.places.iter().filter(|place| !known.contains(&place.path)).cloned());
        merged.places.sort();
    }
    let mut common: Vec<Value> = values.into_values().collect();
    sort_values(&mut common);
    SortReport {
        sort,
        answer: gravest(reports().map(|report| report.answer)),
        names: reports().flat_map(|report| report.names.iter().cloned()).collect(),
        common,
    }
}

/// The most serious of the answers.
fn gravest(answers: impl Iterator<Item = Answer>) -> Answer {
    answers.fold(Answer::default(), |worst, next| if next > worst { next } else { worst })
}

/// The judgement of the project whose map is `map` and whose files write `files`.
pub(in crate::model) fn judgement(files: &Files<'_>, map: &Construction) -> Judgement {
    let scenes: Vec<SceneReport> = map
        .scenes
        .iter()
        .filter_map(|scene| map.units.get(scene.scene).map(|unit| files.scene(scene, &unit.name, &unit.path)))
        .collect();
    let main: Vec<&SceneReport> = scenes.iter().filter(|scene| !scene.aside).collect();
    let mut sorts: Vec<SortReport> = Sort::ALL.into_iter().map(|sort| merged(sort, &main)).collect();
    files.name_merged(&mut sorts, map);
    // A scene left out, or one that reaches an ignored file, opens the answers of the project.
    if map.is_skewed {
        for report in sorts.iter_mut().filter(|report| report.answer != Answer::Bypassed) {
            report.answer = Answer::ToCheck;
        }
    }
    let answer = Answer::of_project(&sorts.iter().map(|report| report.answer).collect::<Vec<_>>());
    let paths: BTreeSet<String> =
        map.scenes.iter().filter(|scene| !scene.aside).flat_map(|scene| scene.files.iter().cloned()).collect();
    let unnameable = files.unnameable(&paths.into_iter().collect::<Vec<_>>());
    // Every override is told; a duplicate is only proposed by a scene that is judged for some sort.
    let mut shadows = Shadows::merged(main.iter().map(|scene| &scene.shadows));
    let judged = main.iter().filter(|scene| scene.sorts.iter().any(|report| report.answer != Answer::ToCheck));
    let proposed = Shadows::merged(judged.map(|scene| &scene.shadows)).duplicates;
    shadows.duplicates.retain(|local| proposed.contains(local));
    // A `let` is deleted only when every scene that reads its file sees the common name.
    shadows.duplicates.retain(|local| {
        let readers = map.scenes.iter().filter(|scene| scene.files.contains(&local.path));
        let mut readers = readers.filter_map(|scene| map.units.get(scene.scene));
        readers.all(|unit| {
            let report = scenes.iter().find(|report| report.path == unit.path);
            report.is_some_and(|report| {
                let found = &report.shadows.duplicates;
                found.iter().any(|other| other.path == local.path && other.line == local.line)
            })
        })
    });
    shadows.duplicates.dedup_by(|next, first| next.path == first.path && next.line == first.line);
    Judgement { scenes, sorts, answer, unnameable, shadows }
}
