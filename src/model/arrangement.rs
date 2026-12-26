//! How the findings of a report are arranged before they are written: sorted by level, file and
//! line, exact repeats dropped, and alike findings gathered in a group. Data only: each form of
//! output writes it its own way.

use crate::model::finding::{Finding, Report};
use crate::model::level::{Level, Levels};
use std::collections::{BTreeMap, BTreeSet};

/// The smallest number of findings a group gathers.
const SMALLEST_GROUP: usize = 3;

/// How much the arrangement keeps apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    /// Repeats dropped, alike findings grouped.
    Grouped,
    /// One entry per finding (`--each`).
    Each,
}

/// The arranged findings of a report.
#[derive(Debug, PartialEq, Eq)]
pub struct Arrangement<'report> {
    /// The faults, the most serious level first.
    pub faults: Vec<Section<'report>>,
    /// The doubts, the most serious level first.
    pub doubts: Vec<Section<'report>>,
    /// Number of findings dropped because an equal one is written.
    pub repeated: usize,
}

/// The findings of one level.
#[derive(Debug, PartialEq, Eq)]
pub struct Section<'report> {
    /// Their level.
    pub level: Level,
    /// Number of findings of the report at this level, repeats included.
    pub count: usize,
    /// In the order of the first finding of each.
    pub entries: Vec<Entry<'report>>,
}

/// One thing to write.
#[derive(Debug, PartialEq, Eq)]
pub enum Entry<'report> {
    /// A finding on its own.
    One(&'report Finding),
    /// Alike findings.
    Group(Group<'report>),
}

/// Findings of one rule whose messages only differ by some parts.
#[derive(Debug, PartialEq, Eq)]
pub struct Group<'report> {
    /// Its first finding, by file then line.
    pub first: &'report Finding,
    /// The message the findings share, around the parts that vary.
    pub message: Vec<Piece<'report>>,
    /// Number of findings.
    pub count: usize,
    /// Where they are, file by file.
    pub files: Vec<FilePlaces<'report>>,
    /// Whether another part than the one of [`Place::parts`] varies.
    pub hidden: bool,
}

/// A stretch of the message of a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece<'report> {
    /// The same in every finding.
    Shared(&'report str),
    /// Not the same.
    Varying,
}

/// The places of a group in one file.
#[derive(Debug, PartialEq, Eq)]
pub struct FilePlaces<'report> {
    /// The file.
    pub path: &'report str,
    /// Its lines, in order.
    pub places: Vec<Place<'report>>,
}

/// One line of a file.
#[derive(Debug, PartialEq, Eq)]
pub struct Place<'report> {
    /// Line number, from 1.
    pub line: usize,
    /// The findings of this line.
    pub findings: Vec<&'report Finding>,
    /// The values of the first varying part on this line; none when the messages are equal.
    pub parts: Vec<&'report str>,
}

/// What stands at each line of each file, as `(path, line, item)`: files and lines in order, the
/// items of one line in the order they come.
pub fn by_place<'path, T>(
    items: impl IntoIterator<Item = (&'path str, usize, T)>,
) -> BTreeMap<&'path str, BTreeMap<usize, Vec<T>>> {
    let mut found: BTreeMap<&str, BTreeMap<usize, Vec<T>>> = BTreeMap::new();
    for (path, line, item) in items {
        found.entry(path).or_default().entry(line).or_default().push(item);
    }
    found
}

/// Arranges the faults and the doubts of `report`.
#[must_use]
pub fn arrange<'report>(report: &'report Report, levels: &Levels, detail: Detail) -> Arrangement<'report> {
    let mut repeated = 0;
    let faults = sections(&report.findings, levels, detail, &mut repeated);
    let doubts = sections(&report.doubts, levels, detail, &mut repeated);
    Arrangement { faults, doubts, repeated }
}

/// For each of `findings`, the number of the group it is in, counted on from `last`; none for a
/// finding written alone. A repeat is in the group of the finding it repeats.
pub fn group_numbers(findings: &[Finding], levels: &Levels, last: &mut usize) -> Vec<Option<usize>> {
    let mut numbers = BTreeMap::new();
    let arranged = sections(findings, levels, Detail::Grouped, &mut 0);
    for entry in arranged.iter().flat_map(|section| &section.entries) {
        let Entry::Group(group) = entry else { continue };
        *last += 1;
        let places = group.files.iter().flat_map(|file| &file.places);
        numbers.extend(places.flat_map(|place| &place.findings).map(|&one| (identity(one), *last)));
    }
    findings.iter().map(|one| numbers.get(&identity(one)).copied()).collect()
}

/// What two findings share when one repeats the other.
fn identity(finding: &Finding) -> (&str, usize, &str, &str) {
    (&finding.path, finding.line, finding.rule, &finding.message)
}

fn sections<'report>(
    findings: &'report [Finding],
    levels: &Levels,
    detail: Detail,
    repeated: &mut usize,
) -> Vec<Section<'report>> {
    let mut by_level: BTreeMap<Level, Vec<&Finding>> = BTreeMap::new();
    for finding in findings {
        by_level.entry(levels.of(finding.rule)).or_default().push(finding);
    }
    by_level
        .into_iter()
        .map(|(level, mut found)| {
            let count = found.len();
            found.sort_by_key(|finding| (&finding.path, finding.line));
            let entries = match detail {
                Detail::Each => found.into_iter().map(Entry::One).collect(),
                Detail::Grouped => {
                    let mut seen = BTreeSet::new();
                    found.retain(|one| seen.insert(identity(one)));
                    *repeated += count - found.len();
                    grouped(&found)
                }
            };
            Section { level, count, entries }
        })
        .collect()
}

/// A rule and the [`group_key`] of a message.
type Key<'report> = (&'report str, Vec<&'report str>);

/// The entries of the sorted findings of one level.
fn grouped<'report>(found: &[&'report Finding]) -> Vec<Entry<'report>> {
    let mut alike: BTreeMap<Key<'report>, Vec<(usize, &Finding)>> = BTreeMap::new();
    for (position, &finding) in found.iter().enumerate() {
        alike.entry((finding.rule, group_key(&finding.message))).or_default().push((position, finding));
    }
    let mut entries: Vec<(usize, Entry<'report>)> = Vec::new();
    for members in alike.into_values() {
        match group(&members) {
            Some(made) => entries.extend(members.first().map(|&(position, _)| (position, Entry::Group(made)))),
            None => entries.extend(members.into_iter().map(|(position, one)| (position, Entry::One(one)))),
        }
    }
    entries.sort_by_key(|&(position, _)| position);
    entries.into_iter().map(|(_, entry)| entry).collect()
}

/// What findings of one rule must share to be in one group: the code that starts the message
/// (`SC2154`), or else the message without its quoted parts and numbers.
fn group_key(message: &str) -> Vec<&str> {
    match code(message) {
        Some(code) => vec![code],
        None => tokens(message).into_iter().step_by(2).collect(),
    }
}

/// The first word of `message` when it is capital letters then digits.
fn code(message: &str) -> Option<&str> {
    let word = message.split(' ').next()?;
    let digits = word.trim_start_matches(|character: char| character.is_ascii_uppercase());
    let is_code =
        digits.len() < word.len() && !digits.is_empty() && digits.chars().all(|character| character.is_ascii_digit());
    is_code.then_some(word)
}

/// `message` cut in turns into fixed text and parts that may vary (quoted with backticks, or a
/// number): fixed text at the even places, parts at the odd ones.
fn tokens(message: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut fixed_from = 0;
    let mut previous = ' ';
    let mut characters = message.char_indices().peekable();
    while let Some((start, character)) = characters.next() {
        let end = if character == '`' {
            message.get(start + 1..).and_then(|rest| rest.find('`')).map(|length| start + length + 2)
        } else if character.is_ascii_digit() && !previous.is_alphanumeric() && previous != '_' {
            let rest = message.get(start..).unwrap_or_default();
            let length = rest.find(|one: char| !one.is_ascii_digit() && one != '.').unwrap_or(rest.len());
            Some(start + rest.get(..length).unwrap_or_default().trim_end_matches('.').len())
        } else {
            None
        };
        previous = character;
        let Some(end) = end else { continue };
        found.extend([message.get(fixed_from..start), message.get(start..end)].map(Option::unwrap_or_default));
        fixed_from = end;
        while let Some((_, skipped)) = characters.next_if(|&(position, _)| position < end) {
            previous = skipped;
        }
    }
    found.push(message.get(fixed_from..).unwrap_or_default());
    found
}

/// The messages of a group, cut into as many tokens each, so that they compare place by place.
/// Messages gathered by their code may differ in any word: they are compared word by word, and
/// those that have not as many words keep their common start and end words around one varying part;
/// the spaces around it stay in the shared text. The code is always in that shared text, also for
/// a message that is its code alone.
fn comparable<'report>(messages: &[&'report str]) -> Vec<Vec<&'report str>> {
    if messages.first().copied().and_then(code).is_none() {
        return messages.iter().map(|message| tokens(message)).collect();
    }
    let spaced: Vec<Vec<&str>> = messages
        .iter()
        .map(|&message| {
            placed_words(message)
                .flat_map(|(offset, word)| {
                    let end = offset + word.len();
                    let bare = (offset < message.len()).then_some(word);
                    [bare, message.get(end..=end)].into_iter().flatten()
                })
                .collect()
        })
        .collect();
    if spaced.windows(2).all(|pair| matches!(pair, [one, next] if one.len() == next.len())) {
        return spaced;
    }
    let placed: Vec<Vec<(usize, &str)>> =
        messages.iter().map(|message| placed_words(message).filter(|(_, word)| !word.is_empty()).collect()).collect();
    let words: Vec<Vec<&str>> = placed.iter().map(|own| own.iter().map(|&(_, word)| word).collect()).collect();
    let Some(first) = words.first() else { return words };
    // One word at least stays for the part of the shortest message, but never the code.
    let free = words.iter().map(Vec::len).min().unwrap_or_default().saturating_sub(1);
    let common_start = words.iter().map(|other| shared(first.iter(), other.iter())).min().unwrap_or_default();
    let start = common_start.min(if free == 0 { 1 } else { free });
    let backwards = |words: &[&'report str]| {
        let mut reversed = words.to_vec();
        reversed.reverse();
        reversed
    };
    let last = backwards(first);
    let common_end = words.iter().map(|other| shared(last.iter(), backwards(other).iter())).min().unwrap_or_default();
    let end = common_end.min(free.saturating_sub(start));
    // The shared start with its space, for a message that stops before.
    let opening =
        messages.iter().zip(&placed).find_map(|(message, own)| message.get(..own.get(start)?.0)).unwrap_or_default();
    messages
        .iter()
        .zip(&placed)
        .map(|(&message, own)| {
            let Some(&(from, _)) = own.get(start) else { return vec![opening, "", ""] };
            let after = own.get(..own.len().saturating_sub(end)).and_then(<[_]>::last);
            let to = after.map_or(message.len(), |&(offset, word)| offset + word.len());
            [message.get(..from), message.get(from..to), message.get(to..)].map(Option::unwrap_or_default).to_vec()
        })
        .collect()
}

/// Each word of `message`, cut at every space, with the byte where it starts: two spaces in a row
/// hold an empty word.
fn placed_words(message: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut next = 0;
    message.split(' ').map(move |word| {
        let start = next;
        next += word.len() + 1;
        (start, word)
    })
}

/// How many items two sequences start with in common.
fn shared<'a>(first: impl Iterator<Item = &'a &'a str>, second: impl Iterator<Item = &'a &'a str>) -> usize {
    first.zip(second).take_while(|(one, other)| one == other).count()
}

/// `pieces` where a list of varying parts, separated by commas only, is one varying part.
fn merged<'report>(pieces: impl Iterator<Item = Piece<'report>>) -> Vec<Piece<'report>> {
    let mut made = Vec::new();
    for piece in pieces {
        if piece == Piece::Varying && made.ends_with(&[Piece::Varying, Piece::Shared(", ")]) {
            made.pop();
        } else {
            made.push(piece);
        }
    }
    made
}

/// The group of the findings of one key, when it is shorter than one line each.
fn group<'report>(members: &[(usize, &'report Finding)]) -> Option<Group<'report>> {
    let (_, first) = *members.first()?;
    let files =
        1 + members.windows(2).filter(|pair| matches!(pair, [(_, one), (_, next)] if one.path != next.path)).count();
    // A first line, then one per file.
    if members.len() < SMALLEST_GROUP || 1 + files >= members.len() {
        return None;
    }
    let messages: Vec<&str> = members.iter().map(|&(_, one)| one.message.as_str()).collect();
    let cut = comparable(&messages);
    let template = cut.first()?;
    let varying: Vec<usize> = template
        .iter()
        .enumerate()
        .filter(|&(at, token)| cut.iter().any(|other| other.get(at) != Some(token)))
        .map(|(at, _)| at)
        .collect();
    let message = merged(
        template
            .iter()
            .enumerate()
            .map(|(at, &token)| if varying.contains(&at) { Piece::Varying } else { Piece::Shared(token) }),
    );
    let found = members.iter().zip(&cut).map(|(&(_, finding), own)| {
        let part = varying.first().and_then(|&at| own.get(at)).copied();
        (finding.path.as_str(), finding.line, (finding, part))
    });
    let placed = by_place(found).into_iter().map(|(path, lines)| {
        let places = lines.into_iter().map(|(line, on_line)| {
            let mut place = Place { line, findings: Vec::new(), parts: Vec::new() };
            for (finding, part) in on_line {
                place.findings.push(finding);
                place.parts.extend(part.filter(|part| !part.is_empty() && !place.parts.contains(part)));
            }
            place
        });
        FilePlaces { path, places: places.collect() }
    });
    let placed = placed.collect();
    Some(Group { first, message, count: members.len(), files: placed, hidden: varying.len() > 1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_parts_and_numbers_are_cut_out() {
        assert_eq!(tokens("12 lines in `a b`, v2 of 1.5."), ["", "12", " lines in ", "`a b`", ", v2 of ", "1.5", "."]);
        assert_eq!(group_key("name `x`"), group_key("name `y`"));
        assert_eq!(group_key("SC2086 Double quote."), ["SC2086"]);
        assert_eq!(tokens("a ` alone"), ["a ` alone"]);
    }

    #[test]
    fn coded_messages_of_different_lengths_keep_their_common_ends() {
        let cut = comparable(&["SC1 a is unused.", "SC1 b c is unused."]);
        assert_eq!(
            cut.iter().map(|tokens| tokens.concat()).collect::<Vec<_>>(),
            ["SC1 a is unused.", "SC1 b c is unused."]
        );
        assert_eq!(cut.first().map(Vec::len), cut.last().map(Vec::len));
    }

    #[test]
    fn a_message_that_is_its_code_alone_keeps_it_in_the_shared_text() {
        for messages in [["SC1", "SC1 x y", "SC1 z"], ["SC1 x y", "SC1", "SC1 z"]] {
            let cut = comparable(&messages);
            let starts: Vec<_> = cut.iter().map(|tokens| tokens.first().copied()).collect();
            assert_eq!(starts, [Some("SC1 "); 3]);
        }
    }
}
