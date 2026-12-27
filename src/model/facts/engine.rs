//! What the engine reads, sends and makes by itself: knowledge of the language.

/// The facts that always exist (`ALWAYS`, `CAPTURES`, `locale` and `screens.count` in the engine).
const ENGINE: &[&str] = &[
    "screen.width",
    "screen.height",
    "screen.index",
    "monitor.width",
    "monitor.height",
    "pointer.x",
    "pointer.y",
    "cursor.x",
    "cursor.y",
    "local.x",
    "local.y",
    "drag.dx",
    "drag.dy",
    "wheel",
    "wheel.x",
    "wheel.y",
    "pinch.scale",
    "key.ctrl",
    "key.shift",
    "key.alt",
    "key.super",
    "lock.held",
    "drag.over",
    "motion.reduced",
    "color.scheme",
    "self.maximized",
    "self.fullscreen",
    "self.active",
    "self.can_minimize",
    "self.can_maximize",
    "self.can_fullscreen",
    "input.idle",
    "camera.on",
    "screen.on",
    "screens.count",
    "locale",
];

/// The last part of the names the engine makes for an element: `list.pinned`, `field.mention`.
const ELEMENT_PARTS: &[&str] = &["mention", "mentioning", "grab", "pinned", "first", "total"];

/// Whether the engine makes `name` by itself.
pub(super) fn made_by_engine(name: &str) -> bool {
    // Only the ends of the name are cut: it may have thousands of parts.
    let start: Vec<&str> = name.splitn(4, '.').collect();
    let mut ends = name.rsplit('.');
    let (last, before, has_more) = (ends.next().unwrap_or_default(), ends.next(), ends.next().is_some());
    ENGINE.contains(&name)
        || matches!(
            start.as_slice(),
            ["screen", _, "name" | "index" | "width" | "height"]
                | ["stream", _, "width" | "height" | "fps" | "live" | "ended" | "error"]
        )
        || (has_more && before == Some("screen") && matches!(last, "index" | "width" | "height"))
        || (before.is_some() && ELEMENT_PARTS.contains(&last))
}

/// The events the engine sends to `on` by itself, without any declaration
/// (`src/logic_luau.rs` of pleamar: `Logic::on_event`, read again in 0.9.0-exp.15 and 0.9.0-exp.17).
pub(super) const ENGINE_EVENTS: &[&str] =
    &["shown", "key", "key_down", "key_up", "link", "copy", "focus", "blur", "frame", "demo", "microphone"];

/// The starts of those it makes from a zone, a field, a fact, a list, a layer or a live source.
pub(super) const ENGINE_EVENT_PREFIXES: &[&str] = &[
    "enter:", "leave:", "press:", "release:", "scroll:", "text:", "submit:", "paste:", "drop:", "fact:", "model:",
    "layer:", "stream:",
];

/// The start of those that a live document sends (`image app = html from page live`): what follows must be
/// the name of such an image, so it is not one of the prefixes above.
pub(super) const DOCUMENT_EVENT_PREFIX: &str = "html:";

/// Names the engine reads that only the rules judging declarations need.
const ENGINE_READ: &[&str] = &["pointer.pressure", "pointer.kind"];

/// Whether the engine reads or sends the fact `name` without any file citing it.
pub(in crate::model) fn is_engine_fact(name: &str) -> bool {
    made_by_engine(name) || ENGINE_READ.contains(&name)
}

/// Whether the engine sends the event `name` by itself.
pub(in crate::model) fn is_engine_event(name: &str) -> bool {
    ENGINE_EVENTS.contains(&name)
}
