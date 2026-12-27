//! The names that the engine gives and takes: keys, services, actions and options, as read in pleamar
//! 0.9.0-exp.17 (`tests/unknown_name.rs` fails when the CI takes another version).

use crate::model::facts::names::closest;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// The modifiers that a rule may write before a key (`key_combo` of `src/language/compiler.rs`).
const MODIFIERS: [&str; 4] = ["Ctrl", "Alt", "Super", "Shift"];

/// What the engine puts before the name of a multimedia key, and what is written instead of it elsewhere.
const MULTIMEDIA: (&str, &str) = ("XF86XK_", "XF86");

/// The names that keys may be given, each with the one that the engine says.
static KEYS: LazyLock<BTreeMap<&str, &str>> = LazyLock::new(|| {
    let lines = include_str!("keys.txt").lines().filter(|line| !line.starts_with('#'));
    lines.map(|line| line.split_once(' ').unwrap_or((line, line))).collect()
});

/// What `sys.watch` follows (`src/language/vocabulary.rs`, `docs/10-luau-logic.md`), besides `files:…`.
pub(in crate::model) const WATCHED: &[&str] = &[
    "apps",
    "audio",
    "audio.level",
    "battery",
    "bluetooth",
    "brightness",
    "clock",
    "clock.seconds",
    "gamepad",
    "media",
    "microphone",
    "network",
    "notification_history",
    "notifications",
    "polkit",
    "thumbnails",
    "tray",
    "video",
    "window",
    "workspaces",
];

/// What `sys.call` and `sys.ask` do (`src/platform/`).
pub(in crate::model) const ACTIONS: &[&str] = &[
    "apps.launch",
    "audio.app_mute",
    "audio.app_volume",
    "audio.default",
    "audio.input",
    "audio.input_mute",
    "audio.mute",
    "audio.step",
    "audio.volume",
    "auth.check",
    "bluetooth.answer",
    "bluetooth.cancel",
    "bluetooth.confirm",
    "bluetooth.connect",
    "bluetooth.disconnect",
    "bluetooth.forget",
    "bluetooth.power",
    "bluetooth.scan",
    "brightness.level",
    "camera.devices",
    "capture.freeze",
    "capture.pixel",
    "clipboard",
    "clipboard.image",
    "clipboard.image.save",
    "clipboard.set",
    "clipboard.uris",
    "env",
    "files.exists",
    "files.folder",
    "files.list",
    "files.pick",
    "files.read",
    "files.remove",
    "files.write",
    "image.data",
    "live values",
    "media.choose",
    "media.next",
    "media.previous",
    "media.seek",
    "media.step",
    "media.toggle",
    "network.connect",
    "network.disconnect",
    "network.forget",
    "network.scan",
    "network.wifi",
    "notifications.clear",
    "notifications.clear_history",
    "notifications.dismiss",
    "notifications.forget",
    "notifications.invoke",
    "notifications.keep",
    "polkit.answer",
    "polkit.cancel",
    "say",
    "screen.outputs",
    "session.lock",
    "session.logout",
    "session.poweroff",
    "session.reboot",
    "session.suspend",
    "terminal.copied",
    "terminal.copy",
    "terminal.find",
    "terminal.find_end",
    "terminal.find_newer",
    "terminal.forget",
    "terminal.paste",
    "terminal.select_all",
    "terminal.selection",
    "terminal.write",
    "thumbnails.live",
    "thumbnails.want",
    "tray.activate",
    "tray.context",
    "tray.menu",
    "tray.menu_click",
    "tray.scroll",
    "tray.secondary",
    "video.audio",
    "video.close",
    "video.loop",
    "video.mute",
    "video.open",
    "video.pause",
    "video.play",
    "video.seek",
    "video.speed",
    "video.subtitle",
    "video.toggle",
    "video.volume",
    "window.activate",
    "window.close",
    "window.minimize",
    "window.restore",
    "workspaces.focus",
];

/// The options of the functions that take a table, with the rank of that table (`docs/10-luau-logic.md`).
pub(in crate::model) const OPTIONS: &[(&str, usize, &[&str])] = &[
    (
        "sound.tone",
        0,
        &["wave", "freq", "to", "ms", "attack", "release", "duty", "volume", "pitch", "pan", "loop", "delay"],
    ),
    (
        "stream.open",
        1,
        &["connect", "spawn", "file", "fps", "loop", "wait", "answers", "cwd", "colour", "range", "camera", "screen"],
    ),
    ("sound.play", 1, &["volume", "pitch", "pan", "loop", "delay"]),
    ("microphone.open", 0, &["device", "rate", "channels"]),
    ("run", 3, &["stdin", "input", "output", "errors", "env", "cwd"]),
    ("spawn", 4, &["input", "errors", "stdin", "env", "cwd"]),
];

/// The options of an image inside a text (`picture_options` of `src/markdown.rs`).
pub(in crate::model) const PICTURE_OPTIONS: &[&str] = &["columns", "fps", "frames", "rows", "size", "width"];

/// The states that the event `microphone` tells (`docs/10-luau-logic.md:241`).
pub(in crate::model) const MICROPHONE_STATES: &[&str] = &["closed", "error", "open"];

/// The fields of each list of a service (`docs/11-language-reference.md:469`).
pub(in crate::model) const LISTS: &[(&str, &str, &[&str])] = &[
    ("network", "networks", &["ssid", "strength", "secure", "known", "active"]),
    ("bluetooth", "devices", &["name", "address", "paired", "connected", "battery", "icon"]),
    ("audio", "outputs", &["id", "name", "default"]),
    ("audio", "inputs", &["id", "name", "default"]),
    ("audio", "apps", &["id", "name", "icon", "binary", "title", "volume", "muted", "playing"]),
    ("media", "players", &["id", "name", "playing", "chosen"]),
    ("window", "list", &["id", "title", "class", "monitor", "active", "minimized", "fullscreen", "maximized"]),
    ("workspaces", "list", &["id", "name", "windows", "monitor", "active"]),
    (
        "apps",
        "list",
        &[
            "name",
            "exec",
            "icon",
            "id",
            "wmclass",
            "local_name",
            "categories",
            "generic_name",
            "comment",
            "keywords",
            "terminal",
            "actions",
        ],
    ),
    ("tray", "list", &["key", "id", "title", "status", "icon", "menu", "tooltip", "tooltip_body"]),
    ("notifications", "list", NOTIFICATION),
    ("notification_history", "list", NOTIFICATION),
];

const NOTIFICATION: &[&str] = &["id", "app", "title", "body", "icon", "image", "urgency", "time", "desktop", "actions"];

/// Why a key never comes under the name it is given.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::model) struct Misnamed {
    pub reason: String,
    /// The name to write instead, when one is likely.
    pub right: Option<String>,
}

/// What is wrong in `written`, the key of an `on key`, with its modifiers.
pub(in crate::model) fn misnamed_combination(written: &str) -> Option<Misnamed> {
    let mut parts: Vec<&str> = written.split('+').collect();
    let key = parts.pop()?;
    if let Some(other) = parts.iter().find(|part| !MODIFIERS.contains(part)) {
        let right = MODIFIERS.iter().find(|name| name.eq_ignore_ascii_case(other)).map(|name| (*name).to_owned());
        let right = right.or_else(|| closest(other, MODIFIERS.iter().copied()));
        let reason = format!("`{other}` is not a modifier (`Ctrl`, `Alt`, `Super`, `Shift`)");
        return Some(Misnamed { reason, right: right.map(|name| written.replacen(other, &name, 1)) });
    }
    let before = written.strip_suffix(key).unwrap_or_default();
    if let Some(wrong) = misnamed(key) {
        // `Shift+Question` needs `question`, not `Shift+question`.
        let right = wrong.right.map(|name| {
            if parts == ["Shift"] && is_written_by_shift(&name) { shifted(&name) } else { format!("{before}{name}") }
        });
        return Some(Misnamed { right, ..wrong });
    }
    (parts == ["Shift"] && is_written_by_shift(key)).then(|| Misnamed {
        reason: "with Shift alone, the engine gives the character that the key writes and does not say `Shift+`"
            .to_owned(),
        right: Some(shifted(key)),
    })
}

/// What is wrong in `written`, the key of an `on keyup` or, when `is_held`, of `held`.
pub(in crate::model) fn misnamed_alone(written: &str, is_held: bool) -> Option<Misnamed> {
    if let Some((_, key)) = written.rsplit_once('+').filter(|(before, key)| !before.is_empty() && !key.is_empty()) {
        let reason = "here a key is named alone, without modifier".to_owned();
        return Some(Misnamed { reason, right: Some(key.to_owned()) });
    }
    if is_held && written.len() == 1 && written.starts_with(|letter: char| letter.is_ascii_uppercase()) {
        let reason = "here a letter is in lower case, whatever is held with it".to_owned();
        return Some(Misnamed { reason, right: Some(written.to_ascii_lowercase()) });
    }
    misnamed(written)
}

/// What is wrong in the name of a key.
fn misnamed(key: &str) -> Option<Misnamed> {
    let is_digit = key.len() == 1 && key.starts_with(|letter: char| letter.is_ascii_digit());
    // `0x1008ff99`: the engine says so a key that has no name (`src/platform/wayland.rs:3434`).
    let is_number = key
        .strip_prefix("0x")
        .is_some_and(|number| !number.is_empty() && number.chars().all(|digit| matches!(digit, '0'..='9' | 'a'..='f')));
    if is_digit || is_number {
        return None;
    }
    let right = match KEYS.get(key) {
        Some(&said) if said == key => return None,
        Some(&said) => Some(said.to_owned()),
        None => likely(key),
    };
    Some(Misnamed { reason: format!("no key is named `{key}`"), right })
}

/// The key that `key`, which none is named, is likely meant to be.
fn likely(key: &str) -> Option<String> {
    let (said, elsewhere) = MULTIMEDIA;
    if let Some(name) = key.strip_prefix(elsewhere).map(|name| format!("{said}{name}")) {
        return if KEYS.contains_key(name.as_str()) { Some(name) } else { closest(&name, KEYS.values().copied()) };
    }
    let same = KEYS.iter().find(|(name, _)| name.eq_ignore_ascii_case(key)).map(|(_, said)| (*said).to_owned());
    same.or_else(|| closest(key, KEYS.values().copied()))
}

/// Whether the key writes a character of ASCII, which Shift changes without being said.
fn is_written_by_shift(key: &str) -> bool {
    const SIGNS: &[&str] = &[
        "space",
        "exclam",
        "quotedbl",
        "numbersign",
        "dollar",
        "percent",
        "ampersand",
        "apostrophe",
        "parenleft",
        "parenright",
        "asterisk",
        "plus",
        "comma",
        "minus",
        "period",
        "slash",
        "colon",
        "semicolon",
        "less",
        "equal",
        "greater",
        "question",
        "at",
        "bracketleft",
        "backslash",
        "bracketright",
        "asciicircum",
        "underscore",
        "grave",
        "braceleft",
        "bar",
        "braceright",
        "asciitilde",
    ];
    (key.len() == 1 && key.is_ascii()) || SIGNS.contains(&key)
}

/// The name of what the key writes with Shift: a letter in upper case; a sign is already itself.
fn shifted(key: &str) -> String {
    if key.len() == 1 { key.to_ascii_uppercase() } else { key.to_owned() }
}
