//! The catalogue of the norms and good practices behind the linter: the only place of their
//! statements and references. Data only: `docs/practices.md` tells it to people (a test keeps both
//! alike) and the view writes its sentences from it.

use crate::model::rules::{
    duplicate, file_dependency, injected_command, layer_call, literal_outside_let, missing_permission, redrawn_motion,
    redrawn_shape, same_value, similar_code, unsafe_script, unused_name, unused_permission, written_secret,
};

/// What sort of source a reference is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nature {
    /// A standard of an international body.
    InternationalStandard,
    /// A specification that anyone can read.
    PublicSpecification,
    /// What the pleamar language itself imposes.
    PleamarLanguage,
    /// What people of the trade commonly do.
    CommonPractice,
}

impl Nature {
    /// The nature in words.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::InternationalStandard => "international standard",
            Self::PublicSpecification => "public specification",
            Self::PleamarLanguage => "pleamar language",
            Self::CommonPractice => "common practice",
        }
    }
}

/// A source of a practice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reference {
    /// Its name.
    pub name: &'static str,
    /// The part cited.
    pub part: &'static str,
    /// Its public address.
    pub address: &'static str,
    /// What sort of source it is.
    pub nature: Nature,
    /// What has to be known about the standing of the source.
    pub status: Option<&'static str>,
    /// How our meaning goes further than that of the source, when it does.
    pub extension: Option<&'static str>,
}

/// What looks after a practice today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// A rule, by the name of its kind.
    Rule(&'static str),
    /// An answer of `--structure`.
    Structure(&'static str),
}

/// What `--structure` calls its answer about the calls that lead nowhere.
pub const UNRESOLVED_ANSWER: &str = "unresolved calls and missing files";

/// What `--structure` calls what is wrong in the names of the folders and files.
pub const FOLDER_FAULTS: &str = "faults of the folders";

/// What `--structure` calls what the folders hold.
pub const FOLDER_NOTES: &str = "notes on the folders";

/// One practice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Practice {
    /// Stable identifier, lowercase words joined by hyphens.
    pub id: &'static str,
    /// What is asked, one sentence.
    pub statement: &'static str,
    /// Why, one sentence.
    pub reason: &'static str,
    /// Its sources, one at least.
    pub references: &'static [Reference],
    /// What looks after it, partly at least; empty when nothing does.
    pub checks: &'static [Check],
}

/// A weakness of ISO/IEC 5055, cited by its CWE number.
const fn weakness(part: &'static str, address: &'static str, extension: Option<&'static str>) -> Reference {
    Reference {
        name: "ISO/IEC 5055:2021",
        part,
        address,
        nature: Nature::InternationalStandard,
        status: None,
        extension,
    }
}

/// A weakness of the public list of MITRE that ISO/IEC 5055 does not hold, cited by its CWE number.
const fn listed_weakness(part: &'static str, address: &'static str) -> Reference {
    Reference {
        name: "Common Weakness Enumeration",
        part,
        address,
        nature: Nature::PublicSpecification,
        status: None,
        extension: None,
    }
}

const FEATURE_SLICED_ADDRESS: &str = "https://feature-sliced.design/docs/reference/layers";

/// A part of the layers of Feature-Sliced Design.
const fn feature_sliced(part: &'static str, extension: Option<&'static str>) -> Reference {
    Reference {
        name: "Feature-Sliced Design",
        part,
        address: FEATURE_SLICED_ADDRESS,
        nature: Nature::CommonPractice,
        status: None,
        extension,
    }
}

/// A drawing, an animation, a piece of code is written once.
pub const WRITTEN_ONCE: Practice = Practice {
    id: "written-once",
    statement: "A drawing, an animation or a piece of code is written once.",
    reason: "A copy does not follow when the original changes.",
    references: &[weakness("CWE-1041", "https://cwe.mitre.org/data/definitions/1041.html", None)],
    checks: &[
        Check::Rule(duplicate::NAME),
        Check::Rule(similar_code::NAME),
        Check::Rule(redrawn_shape::NAME),
        Check::Rule(redrawn_motion::NAME),
        Check::Structure("repeated drawings, animations and sequences of calls"),
    ],
};

/// Repeated values have one name in one place.
pub const NAMED_VALUES: Practice = Practice {
    id: "named-values",
    statement: "A colour, a size or a duration that is repeated has a name, given in one place.",
    reason: "The value then changes everywhere by changing it there.",
    references: &[
        Reference {
            name: "Design Tokens Format Module 2025.10",
            part: "the format of design tokens",
            address: "https://www.designtokens.org/TR/2025.10/format/",
            nature: Nature::PublicSpecification,
            status: Some("Report of a community group: neither a W3C standard nor on the way to being one."),
            extension: None,
        },
        weakness(
            "CWE-1052",
            "https://cwe.mitre.org/data/definitions/1052.html",
            Some("The weakness is about a literal that initialises data; we apply it to any repeated value."),
        ),
    ],
    checks: &[
        Check::Rule(literal_outside_let::NAME),
        Check::Rule(same_value::NAME),
        Check::Structure("common colours, durations and text sizes"),
    ],
};

/// Pieces are separate.
pub const SEPARATE_PARTS: Practice = Practice {
    id: "separate-parts",
    statement: "Pieces are kept apart, so that each can be reused and changed on its own.",
    reason: "A change then stays within the piece it is about.",
    references: &[Reference {
        name: "ISO/IEC 25010:2023",
        part: "maintainability",
        address: "https://www.iso.org/",
        nature: Nature::InternationalStandard,
        status: None,
        extension: None,
    }],
    checks: &[Check::Structure("assembled pieces and long files holding several pages")],
};

/// Stages go from the most generic to the most specific.
pub const GENERIC_TO_SPECIFIC: Practice = Practice {
    id: "generic-to-specific",
    statement: "The stages go from the most generic to the most specific: values, components, assembled pieces, pages.",
    reason: "One knows where to look for a piece and where to put a new one.",
    references: &[
        Reference {
            name: "Atomic Design",
            part: "chapter 2",
            address: "https://atomicdesign.bradfrost.com/chapter-2/",
            nature: Nature::CommonPractice,
            status: None,
            extension: Some("Our stages are not the stages of the source."),
        },
        feature_sliced("Layers", Some("Our stages are not the layers of the source.")),
    ],
    checks: &[],
};

/// Calls go towards the generic.
pub const CALLS_GO_DOWN: Practice = Practice {
    id: "calls-go-down",
    statement: "A folder only calls stages more generic than its own.",
    reason: "A generic piece that depends on a specific one can no longer be reused without it.",
    references: &[
        feature_sliced("the import rule on layers", None),
        weakness(
            "CWE-1054",
            "https://cwe.mitre.org/data/definitions/1054.html",
            Some(
                "The weakness is about a call that skips a layer other than a common utility one; we also ask for the direction.",
            ),
        ),
    ],
    checks: &[Check::Rule(layer_call::NAME)],
};

/// Folders of one rank do not call each other.
pub const PEERS_APART: Practice = Practice {
    id: "peers-apart",
    statement: "Two folders of the same rank do not call each other; what they share goes down.",
    reason: "Each of them can then change or leave without the other.",
    references: &[feature_sliced("the import rule on layers", None)],
    checks: &[Check::Rule(layer_call::NAME)],
};

/// No circle.
pub const NO_CYCLE: Practice = Practice {
    id: "no-cycle",
    statement: "Neither folders nor files call each other in a circle.",
    reason: "No piece of a circle can be understood or changed alone.",
    references: &[weakness("CWE-1047", "https://cwe.mitre.org/data/definitions/1047.html", None)],
    checks: &[Check::Rule(layer_call::NAME), Check::Rule(file_dependency::NAME)],
};

/// Each file imports what it uses.
pub const DECLARED_IMPORTS: Practice = Practice {
    id: "declared-imports",
    statement: "A file imports itself what it uses, with nothing that is missing or unused.",
    reason: "What a file depends on is then read in the file itself.",
    references: &[
        Reference {
            name: "pleamar language reference",
            part: "`import`",
            address: "https://github.com/k4ditano/pleamar/blob/main/docs/11-language-reference.md",
            nature: Nature::PleamarLanguage,
            status: Some(
                "The engine refuses a path that leads to no file, imports in a circle, and a `strict` library that reads a name of the scene; the rest of the practice is usage.",
            ),
            extension: None,
        },
        Reference {
            name: "ESLint",
            part: "`no-unused-vars`",
            address: "https://eslint.org/docs/latest/rules/no-unused-vars",
            nature: Nature::CommonPractice,
            status: None,
            extension: Some("The source is about variables of JavaScript; we apply it to imports."),
        },
    ],
    checks: &[Check::Structure(UNRESOLVED_ANSWER), Check::Rule(file_dependency::NAME)],
};

/// No dead piece.
pub const NO_DEAD_PART: Practice = Practice {
    id: "no-dead-part",
    statement: "There is no piece that nothing calls.",
    reason: "A dead piece is read and maintained for nothing.",
    references: &[weakness(
        "CWE-561",
        "https://cwe.mitre.org/data/definitions/561.html",
        Some("The weakness is about code that can never run; we also count a declaration that nothing cites."),
    )],
    checks: &[Check::Rule(unused_name::NAME), Check::Structure("components never called")],
};

/// A folder has one role.
pub const ONE_ROLE_PER_FOLDER: Practice = Practice {
    id: "one-role-per-folder",
    statement: "A folder has one role, and its name says it.",
    reason: "The name is enough to know what the folder holds.",
    references: &[feature_sliced(
        "Layers",
        Some("The source fixes the role of each layer; we ask for one role in any folder."),
    )],
    checks: &[Check::Structure(FOLDER_NOTES)],
};

/// Sibling names are written alike.
pub const SAME_CASE_NAMES: Practice = Practice {
    id: "same-case-names",
    statement: "Sibling folders and files are written in the same way, and no two names differ only by their case.",
    reason: "A name is then guessed rightly, and means one file on every file system.",
    references: &[Reference {
        name: "Google developer documentation style guide",
        part: "Filenames and file types",
        address: "https://developers.google.com/style/filenames",
        nature: Nature::CommonPractice,
        status: None,
        extension: Some(
            "The guide advises lowercase and accepts consistency with what exists; we keep the regular writing of the project.",
        ),
    }],
    checks: &[Check::Structure(FOLDER_FAULTS)],
};

/// A command holds no value from outside.
pub const NO_INJECTED_COMMAND: Practice = Practice {
    id: "no-injected-command",
    statement: "A script given to an interpreter holds no value that comes from outside.",
    reason: "The interpreter runs whatever the value contains.",
    references: &[
        weakness("CWE-77", "https://cwe.mitre.org/data/definitions/77.html", None),
        listed_weakness("CWE-78", "https://cwe.mitre.org/data/definitions/78.html"),
    ],
    checks: &[Check::Rule(injected_command::NAME)],
};

/// No secret in the code.
pub const NO_WRITTEN_SECRET: Practice = Practice {
    id: "no-written-secret",
    statement: "No password, token or key is written in the project.",
    reason: "Whoever reads the project has it, and its history keeps it.",
    references: &[weakness("CWE-798", "https://cwe.mitre.org/data/definitions/798.html", None)],
    checks: &[Check::Rule(written_secret::NAME)],
};

/// A script lets nobody else act on the machine.
pub const SAFE_SCRIPTS: Practice = Practice {
    id: "safe-scripts",
    statement: "A script runs only what it has checked, talks to the right machine in private, and lets nobody else write its files.",
    reason: "Someone else could otherwise choose what the machine runs.",
    references: &[
        weakness("CWE-732", "https://cwe.mitre.org/data/definitions/732.html", None),
        listed_weakness("CWE-494", "https://cwe.mitre.org/data/definitions/494.html"),
        listed_weakness("CWE-295", "https://cwe.mitre.org/data/definitions/295.html"),
        listed_weakness("CWE-319", "https://cwe.mitre.org/data/definitions/319.html"),
    ],
    checks: &[Check::Rule(unsafe_script::NAME)],
};

/// Only what is used is allowed.
pub const LEAST_PRIVILEGE: Practice = Practice {
    id: "least-privilege",
    statement: "A scene is allowed only what it uses.",
    reason: "What is allowed for nothing still serves whoever takes over the logic.",
    references: &[listed_weakness("CWE-250", "https://cwe.mitre.org/data/definitions/250.html")],
    checks: &[Check::Rule(missing_permission::NAME), Check::Rule(unused_permission::NAME)],
};

/// Every practice, from the values to the names, then the security.
pub const PRACTICES: &[Practice] = &[
    WRITTEN_ONCE,
    NAMED_VALUES,
    SEPARATE_PARTS,
    GENERIC_TO_SPECIFIC,
    CALLS_GO_DOWN,
    PEERS_APART,
    NO_CYCLE,
    DECLARED_IMPORTS,
    NO_DEAD_PART,
    ONE_ROLE_PER_FOLDER,
    SAME_CASE_NAMES,
    NO_INJECTED_COMMAND,
    NO_WRITTEN_SECRET,
    SAFE_SCRIPTS,
    LEAST_PRIVILEGE,
];
