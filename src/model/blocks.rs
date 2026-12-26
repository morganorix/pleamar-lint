//! The one walk through the blocks of a `.plm` file: each line of its outline, the block it is
//! written in, the component it declares and the call of the project that it is. What a reader does
//! with them is its own.

use crate::core::plm::tree::Tree;
use crate::core::plm::{Token, name_of};
use crate::model::ReadFile;
use crate::model::facts::outline::Step;
use crate::model::structure::{Construction, UnitKind};
use std::collections::BTreeMap;
use std::ops::Range;

/// The calls of each line of each file.
pub(in crate::model) type Sites<'map> = BTreeMap<(&'map str, usize, &'map str), Option<usize>>;

/// A line that is a call of the project.
#[derive(Debug, Clone, Copy)]
pub(in crate::model) struct Call {
    /// The unit called, when it is found.
    pub unit: Option<usize>,
}

/// One property or header of a file.
pub(in crate::model) struct Written<'walk> {
    pub statement: &'walk [Token],
    pub tree: &'walk Tree<'walk>,
    /// Its words in the tree.
    pub range: Range<usize>,
    /// Whether a block follows.
    pub opens: bool,
    /// Its first name.
    pub head: Option<&'walk str>,
    /// Its first line.
    pub line: usize,
    /// The call of the project that it is, when it is one.
    pub site: Option<Call>,
    /// The component of the project whose body it opens.
    pub declared: Option<usize>,
}

/// What reads the blocks of a file.
///
/// Each reader keeps itself the component around a block, as they do not keep the same ones: one
/// only the generic and shared components, another every component.
pub(in crate::model) trait Reader {
    /// What it keeps for each open block.
    type Block;

    /// Reads one line written in `block`, and gives what the block it opens would be.
    fn read(&mut self, block: Option<&mut Self::Block>, written: &Written<'_>) -> Self::Block;

    /// A block is closed, by its brace or by the end of the file.
    fn close(&mut self, _block: Self::Block) {}
}

/// Walks `read`, from the block `root` of what is written around all others.
pub(in crate::model) fn walk<Read: Reader>(
    read: &ReadFile<'_>,
    map: &Construction,
    sites: &Sites<'_>,
    root: Read::Block,
    reader: &mut Read,
) {
    let path = read.source().path;
    let tree = read.scene();
    let mut blocks = vec![root];
    for step in read.outline() {
        let written = match step {
            Step::Written(written) => written,
            Step::Closed(_) => {
                if let Some(block) = blocks.pop() {
                    reader.close(block);
                }
                continue;
            }
        };
        let head = name_of(written.words.first());
        let line = written.line;
        let site = head.and_then(|head| sites.get(&(path, line, head))).map(|&unit| Call { unit });
        let declared = (written.opens && head == Some("component"))
            .then(|| name_of(written.words.get(1)))
            .flatten()
            .and_then(|name| {
                map.units.iter().position(|unit| {
                    unit.path == path && unit.name == name && matches!(unit.kind, UnitKind::Component(_))
                })
            });
        let opens = written.opens;
        let written = Written {
            statement: &written.words,
            tree,
            range: written.range.clone(),
            opens,
            head,
            line,
            site,
            declared,
        };
        let opened = reader.read(blocks.last_mut(), &written);
        if opens {
            blocks.push(opened);
        }
    }
    for block in blocks {
        reader.close(block);
    }
}
