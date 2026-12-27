//! What the engine allows by the `permissions` of a scene (`src/permissions.rs` of pleamar
//! 0.9.0-exp.17, compared as there). A test asks to read it again when the CI takes another version.

use crate::model::facts::said::Allowed;
use crate::model::facts::scope::service_of;
use core::net::IpAddr;

/// The programs that run whatever text or file they are given (`INTERPRETERS`).
const INTERPRETERS: [&str; 12] =
    ["sh", "bash", "zsh", "fish", "dash", "python", "python3", "perl", "ruby", "node", "lua", "env"];

/// The variables that decide which code a program runs (`LOADS_CODE`).
const LOADS_CODE: [&str; 33] = [
    "PATH",
    "ENV",
    "BASH_ENV",
    "BASHOPTS",
    "SHELLOPTS",
    "PS4",
    "PROMPT_COMMAND",
    "IFS",
    "ZDOTDIR",
    "NODE_OPTIONS",
    "NODE_PATH",
    "PERL5OPT",
    "PERL5LIB",
    "PERLLIB",
    "PERL5DB",
    "RUBYOPT",
    "RUBYLIB",
    "JAVA_TOOL_OPTIONS",
    "_JAVA_OPTIONS",
    "JDK_JAVA_OPTIONS",
    "CLASSPATH",
    "GCONV_PATH",
    "GTK_MODULES",
    "GTK_PATH",
    "GIO_EXTRA_MODULES",
    "GIO_MODULE_DIR",
    "QT_PLUGIN_PATH",
    "LESSOPEN",
    "LESSCLOSE",
    "PAGER",
    "EDITOR",
    "VISUAL",
    "BROWSER",
];

/// The same, by how they begin (`LOADS_CODE_PREFIX`).
const LOADS_CODE_PREFIXES: [&str; 9] =
    ["LD_", "DYLD_", "PYTHON", "LUA_", "GIT_", "NPM_CONFIG_", "HOME", "XDG_CONFIG_", "XDG_DATA_"];

/// The variables that a library may set without asking (`HARMLESS`), with those that begin with `LC_`.
const HARMLESS: [&str; 9] =
    ["LANG", "LANGUAGE", "TZ", "NO_COLOR", "FORCE_COLOR", "TERM", "COLORTERM", "COLUMNS", "LINES"];

/// What the logic asks the engine for, that a permission must allow.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::model) enum Need {
    /// A program and its arguments, `None` for one that the code does not write; no list at all when
    /// the arguments cannot be read.
    Program(String, Option<Vec<Option<String>>>),
    /// A service that is listened to or asked.
    Service(String),
    /// A command to a service.
    Command(String),
    /// The scene that is told something.
    Scene(String),
    /// The machine that a live picture comes from.
    Host(String),
    /// The variable that a program is given.
    Variable(String),
}

/// What the engine answers to a need.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::model) enum Answer {
    Allowed,
    Refused,
    /// It depends on arguments that the code does not write.
    Unsure,
}

/// The name of a machine, and its port when it says one (`split_host`).
fn split_host(written: &str) -> (String, Option<&str>) {
    let written = written.trim();
    if let Some((host, after)) = written.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
        return (host.to_ascii_lowercase(), after.strip_prefix(':'));
    }
    match written.rsplit_once(':') {
        // Several colons without brackets: an IPv6 address alone.
        Some((host, port)) if !host.contains(':') => (host.to_ascii_lowercase(), Some(port)),
        _ => (written.to_ascii_lowercase(), None),
    }
}

/// Whether the machine `host` is this one.
fn is_local(host: &str) -> bool {
    host == "localhost" || host.parse::<IpAddr>().is_ok_and(|address| address.is_loopback())
}

/// Whether the variable `name` decides which code a program runs (`loads_code`).
fn loads_code(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    LOADS_CODE.contains(&name.as_str()) || LOADS_CODE_PREFIXES.iter().any(|start| name.starts_with(start))
}

/// Whether `declared` (`node tools/usage.js`) allows `program` with `arguments` (`command_allowed`).
fn runs(declared: &str, program: &str, arguments: Option<&[Option<String>]>) -> Answer {
    let mut words = declared.split_whitespace();
    if words.next() != Some(program) {
        return Answer::Refused;
    }
    let mut answer = Answer::Allowed;
    for (rank, word) in words.enumerate() {
        match arguments.map(|all| all.get(rank)) {
            Some(Some(Some(written))) if written == word => {}
            Some(Some(Some(_)) | None) => return Answer::Refused,
            Some(Some(None)) | None => answer = Answer::Unsure,
        }
    }
    answer
}

impl Need {
    /// What the engine answers when `allowed` is all that the permissions say. A library, whose
    /// logic someone else wrote, `is_library`.
    pub(in crate::model) fn answer(&self, allowed: &[&Allowed], is_library: bool) -> Answer {
        let of = |kind: &'static str| allowed.iter().filter(move |one| one.kind == kind).map(|one| one.name.as_str());
        let has_service = |name: &str| of("services").any(|one| one == name);
        let is_allowed = match self {
            Self::Program(program, arguments) => {
                let answers: Vec<Answer> = of("run").map(|one| runs(one, program, arguments.as_deref())).collect();
                let first = [Answer::Allowed, Answer::Unsure].into_iter().find(|answer| answers.contains(answer));
                return first.unwrap_or(Answer::Refused);
            }
            Self::Service(name) => {
                let service = service_of(name);
                has_service(service) || has_service(&format!("{service}.*"))
            }
            Self::Command(name) => {
                has_service(name)
                    || has_service(&format!("{}.*", service_of(name)))
                    || (name == "clipboard.image.save" && has_service("clipboard"))
            }
            Self::Scene(scene) => {
                of("services").any(|one| one == "say:*" || one.strip_prefix("say:") == Some(scene.as_str()))
            }
            Self::Host(written) => {
                let (host, port) = split_host(written);
                // Several may be written in one text.
                let mut declared = of("hosts").flat_map(|one| one.split(',')).map(split_host);
                written.starts_with("unix:")
                    || is_local(&host)
                    || declared.any(|(name, asked)| {
                        name == host && asked.is_none_or(|asked| asked == "*" || Some(asked) == port)
                    })
            }
            Self::Variable(name) => {
                let upper = name.to_ascii_uppercase();
                let is_harmless = HARMLESS.contains(&upper.as_str()) || upper.starts_with("LC_");
                of("env").any(|one| one == name) || (!loads_code(name) && (is_harmless || !is_library))
            }
        };
        if is_allowed { Answer::Allowed } else { Answer::Refused }
    }

    /// What to write in the `permissions`.
    pub(in crate::model) fn line(&self) -> String {
        match self {
            Self::Program(program, _) => format!("run: \"{program}\""),
            Self::Service(name) => format!("services: \"{}\"", service_of(name)),
            Self::Command(name) => format!("services: \"{name}\""),
            Self::Scene(scene) => format!("services: \"say:{scene}\""),
            Self::Host(host) => format!("hosts: \"{host}\""),
            Self::Variable(name) => format!("env: \"{name}\""),
        }
    }
}

/// Why `allowed` lets the logic do more than its text says; nothing for what is precise.
pub(in crate::model) fn too_wide(allowed: &Allowed) -> Option<&'static str> {
    let name = allowed.name.as_str();
    let is_interpreter = || {
        let program = name.rsplit('/').next().unwrap_or(name);
        !name.contains(' ') && INTERPRETERS.contains(&program)
    };
    match allowed.kind.as_str() {
        "run" if is_interpreter() => {
            Some("lets the logic run any command: which script does it run? Write it after the program")
        }
        "services" if name == "say:*" => {
            Some("lets the logic give orders to any scene: which ones does it talk to? Name them (`say:bar`)")
        }
        "env" if loads_code(name) => {
            Some("lets the logic choose the code that its programs load: is it needed? Leave it out if not")
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(kind: &str, name: &str) -> Allowed {
        Allowed { kind: kind.to_owned(), name: name.to_owned(), line: 1 }
    }

    fn answer(need: &Need, kind: &str, name: &str) -> Answer {
        need.answer(&[&allowed(kind, name)], false)
    }

    /// `permissions.rs:196` and `:208`.
    #[test]
    fn a_program_is_compared_by_its_exact_name_and_its_first_arguments() {
        let run = |arguments: Option<&[Option<&str>]>| {
            let arguments = arguments.map(|all| all.iter().map(|one| one.map(str::to_owned)).collect());
            Need::Program("node".to_owned(), arguments)
        };
        assert_eq!(answer(&run(Some(&[])), "run", "node"), Answer::Allowed);
        assert_eq!(answer(&run(None), "run", "node"), Answer::Allowed);
        assert_eq!(answer(&run(Some(&[])), "run", "/usr/bin/node"), Answer::Refused);
        assert_eq!(answer(&run(Some(&[Some("a.js"), Some("b")])), "run", "node a.js"), Answer::Allowed);
        assert_eq!(answer(&run(Some(&[Some("b.js")])), "run", "node a.js"), Answer::Refused);
        assert_eq!(answer(&run(Some(&[])), "run", "node a.js"), Answer::Refused);
        assert_eq!(answer(&run(Some(&[None])), "run", "node a.js"), Answer::Unsure);
        assert_eq!(answer(&run(None), "run", "node a.js"), Answer::Unsure);
        assert_eq!(answer(&run(None), "run", "python"), Answer::Refused);
    }

    /// `permissions.rs:221` and `:244`.
    #[test]
    fn listening_is_not_commanding() {
        let listened = Need::Service("audio.volume".to_owned());
        let commanded = Need::Command("audio.volume".to_owned());
        assert_eq!(answer(&listened, "services", "audio"), Answer::Allowed);
        assert_eq!(answer(&commanded, "services", "audio"), Answer::Refused);
        assert_eq!(answer(&listened, "services", "audio.volume"), Answer::Refused);
        assert_eq!(answer(&commanded, "services", "audio.volume"), Answer::Allowed);
        assert_eq!(answer(&listened, "services", "audio.*"), Answer::Allowed);
        assert_eq!(answer(&commanded, "services", "audio.*"), Answer::Allowed);
        let saved = Need::Command("clipboard.image.save".to_owned());
        assert_eq!(answer(&saved, "services", "clipboard"), Answer::Allowed);
        let told = Need::Scene("bar".to_owned());
        assert_eq!(answer(&told, "services", "say:bar"), Answer::Allowed);
        assert_eq!(answer(&told, "services", "say:*"), Answer::Allowed);
        assert_eq!(answer(&told, "services", "say:dock"), Answer::Refused);
    }

    /// `permissions.rs:274` to `:306`, and `logic_luau.rs:440` for this machine.
    #[test]
    fn a_machine_is_compared_with_its_port_when_one_is_said() {
        let host = |written: &str| Need::Host(written.to_owned());
        assert_eq!(answer(&host("cam.local:80"), "hosts", "CAM.local"), Answer::Allowed);
        assert_eq!(answer(&host("cam.local:80"), "hosts", "a.local, cam.local:*"), Answer::Allowed);
        assert_eq!(answer(&host("cam.local:80"), "hosts", "cam.local:81"), Answer::Refused);
        assert_eq!(answer(&host("[fe80::1]:80"), "hosts", "fe80::1"), Answer::Allowed);
        for local in ["localhost:80", "127.0.0.1:80", "[::1]:80", "unix:/run/feed"] {
            assert_eq!(answer(&host(local), "hosts", "cam.local"), Answer::Allowed, "{local}");
        }
    }

    /// `permissions.rs:82`.
    #[test]
    fn a_variable_that_loads_code_must_be_named() {
        let set = |name: &str| Need::Variable(name.to_owned());
        assert_eq!(set("LD_PRELOAD").answer(&[], false), Answer::Refused);
        assert_eq!(set("Path").answer(&[], false), Answer::Refused);
        assert_eq!(set("MY_NAME").answer(&[], false), Answer::Allowed);
        assert_eq!(set("MY_NAME").answer(&[], true), Answer::Refused);
        assert_eq!(set("LC_TIME").answer(&[], true), Answer::Allowed);
        assert_eq!(answer(&set("PATH"), "env", "PATH"), Answer::Allowed);
    }
}
