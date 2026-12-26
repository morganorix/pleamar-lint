//! The one walk through the blocks of a `.plm` file: each statement, the block it is written in,
//! the component it declares and the call of the project that it is. What a reader does with them
//! is its own.

use crate::core::plm::{Token, name_of, split_tokens};
use crate::model::facts::statements::statements;
use crate::model::source::Source;
use crate::model::structure::{Construction, UnitKind};
use std::collections::BTreeMap;

/// The calls of each line of each file.
pub(in crate::model) type Sites<'map> = BTreeMap<(&'map str, usize, &'map str), Option<usize>>;

/// A statement that is a call of the project.
#[derive(Debug, Clone, Copy)]
pub(in crate::model) struct Call {
    /// The unit called, when it is found.
    pub unit: Option<usize>,
}

/// One statement of a file.
pub(in crate::model) struct Written<'walk> {
    pub statement: &'walk [Token],
    pub ends: Option<&'static str>,
    /// Its first name.
    pub head: Option<&'walk str>,
    /// Its first line, 0 when it is empty.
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

    /// Reads one statement written in `block`, and gives what the block it opens would be.
    fn read(&mut self, block: Option<&mut Self::Block>, written: &Written<'_>) -> Self::Block;

    /// A block is closed, by its brace or by the end of the file.
    fn close(&mut self, _block: Self::Block) {}
}

/// Walks the statements of `source`, from the block `root` of what is written around all others.
pub(in crate::model) fn walk<Read: Reader>(
    source: &Source<'_>,
    map: &Construction,
    sites: &Sites<'_>,
    root: Read::Block,
    reader: &mut Read,
) {
    let mut blocks = vec![root];
    for (statement, ends) in statements(&split_tokens(source.text)) {
        let head = name_of(statement.first());
        let line = statement.first().map_or(0, |token| token.line);
        let site = head.and_then(|head| sites.get(&(source.path, line, head))).map(|&unit| Call { unit });
        let declared = (ends == Some("{") && head == Some("component"))
            .then(|| name_of(statement.get(1)))
            .flatten()
            .and_then(|name| {
                map.units.iter().position(|unit| {
                    unit.path == source.path && unit.name == name && matches!(unit.kind, UnitKind::Component(_))
                })
            });
        let written = Written { statement: &statement, ends, head, line, site, declared };
        let opened = reader.read(blocks.last_mut(), &written);
        match ends {
            Some("{") => blocks.push(opened),
            Some("}") => {
                if let Some(block) = blocks.pop() {
                    reader.close(block);
                }
            }
            _ => {}
        }
    }
    for block in blocks {
        reader.close(block);
    }
}
