//! `refused-argument`: for each thing that the engine refuses, a faulty case, a right one beside, and what
//! is only asked about. The lines named are those of pleamar 0.9.0-exp.17.

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::finding::Finding;
use pleamar_lint::model::rules::{active_rules, check_together};
use pleamar_lint::model::source::Source;

/// The version of the engine whose refusals the rule knows.
const ENGINE: &str = "v0.9.0-exp.17";

/// What `refused-argument` says of files, given as path then content.
fn check(files: &[(&str, &str)]) -> Vec<Finding> {
    let text = "[rules.refused-argument]\nfiles = [\"**/*\"]\n";
    let rules = active_rules(&Configuration::parse(text).unwrap());
    let rule = rules.first().unwrap();
    let sources: Vec<Source<'_>> = files.iter().map(|&(path, text)| Source { path, text }).collect();
    let mut findings = check_together(rule, &sources, &[rule.name()]);
    findings.sort();
    findings
}

/// What it says of a logic alone.
fn said(logic: &str) -> Vec<Finding> {
    check(&[("s.luau", logic)])
}

/// Asserts one fault on the first line of `logic`, which holds `part`.
#[track_caller]
fn assert_refused(logic: &str, part: &str) {
    let findings = said(logic);
    let [one] = findings.as_slice() else { panic!("one fault for {logic}: {findings:?}") };
    assert!(!one.doubt, "a fault, not a question: {one:?}");
    assert_eq!((one.path.as_str(), one.line), ("s.luau", 1));
    assert!(one.message.contains(part), "{}", one.message);
}

/// Asserts one question, on `line` of `path`, which holds `part`.
#[track_caller]
fn assert_asked(findings: &[Finding], path: &str, line: usize, part: &str) {
    let [one] = findings else { panic!("one question: {findings:?}") };
    assert!(one.doubt, "a question, not a fault: {one:?}");
    assert_eq!((one.path.as_str(), one.line), (path, line));
    assert!(one.message.contains(part), "{}", one.message);
}

/// Asserts that nothing is said of any of these logics.
#[track_caller]
fn assert_right(logics: &[&str]) {
    for logic in logics {
        assert_eq!(said(logic), [], "{logic}");
    }
}

#[test]
fn refusals_were_read_in_the_engine_that_the_ci_takes() {
    let workflow = include_str!("../.github/workflows/check.yml");
    assert!(
        workflow.contains(&format!("PLEAMAR_TAG: {ENGINE}\n")),
        "the CI takes another engine: read again the lines that this file names, correct `src/model/facts/refused.rs` \
         and `src/model/facts/engine_calls.rs`, then write the new version here"
    );
}

/// `path_in` (`platform/files.rs:26`), for `files.*` and `microphone.record` (`logic_luau.rs:1683`).
#[test]
fn file_outside_what_the_engine_keeps_for_the_scene_is_a_fault() {
    assert_refused("sys.ask(\"files.read\", \"../secret.txt\")\n", "`../secret.txt`");
    assert_refused("sys.ask(\"files.read\", \"../other.json\", \"json\")\n", "without `..`");
    assert_refused("sys.ask(\"files.exists\", \"/etc/passwd\")\n", "`/etc/passwd`");
    assert_refused("sys.call(\"files.write\", \"my notes.txt\", text)\n", "`my notes.txt`");
    assert_refused("pcall(sys.call, \"files.remove\", \"a//b\")\n", "`a//b`");
    assert_refused("microphone.record(\"../note.wav\")\n", "`../note.wav`");
    assert_right(&[
        "sys.ask(\"files.read\", \"day/notes_1.json\", \"json\")\n",
        "sys.call(\"files.write\", \"été-1.txt\", text)\n",
        "microphone.record(\"note.wav\")\n",
        "sys.ask(\"files.read\", name)\n",
        "sys.ask(\"audio.volume\", \"../x\")\n",
    ]);
}

/// `sound.play` and `load` (`logic_luau.rs:1524`), `stream.open` (`:1811`), `require` (`:2234`), `canvas.save`
/// and `load` (`logic_canvas.rs:114`).
#[test]
fn file_outside_the_folder_of_the_logic_is_a_fault() {
    assert_refused("sound.play(\"../coin.wav\")\n", "`../coin.wav`");
    assert_refused("sound.load(\"/usr/share/coin.ogg\")\n", "nor a first `/`");
    assert_refused("stream.open(\"tab\", { file = \"/etc/film.mjpeg\" })\n", "`/etc/film.mjpeg`");
    assert_refused("local shared = require(\"../shared\")\n", "`../shared`");
    assert_refused("canvas.save(\"art\", \"../art.png\")\n", "`../art.png`");
    assert_right(&[
        "sound.play(\"sounds/coin.wav\")\n",
        "stream.open(\"tab\", { file = \"film.mjpeg\" })\n",
        "local shared = require(\"lib/shared\")\n",
        "canvas.save(\"art\", \"out/art.png\")\n",
        // A scene may write a whole path that leads to its own folder.
        "canvas.load(\"art\", \"/home/me/scene/art.png\")\n",
        // What the project defines is not the function of the engine.
        "local function require(name) return name end\nrequire(\"../shared\")\n",
    ]);
}

/// `microphone.record` (`logic_luau.rs:1678`): any case, as long as it is `.wav`.
#[test]
fn recording_that_is_no_wav_is_a_fault() {
    assert_refused("microphone.record(\"notes.mp3\")\n", "not named `.wav`");
    assert_right(&["microphone.record(\"Notes.WAV\")\n"]);
}

/// `read` (`platform/sound.rs:274`) looks at what the file holds, which its name does not prove.
#[test]
fn sound_of_another_kind_is_asked_about() {
    assert_asked(&said("sound.play(\"coin.mp3\")\n"), "s.luau", 1, "neither a WAV nor an Ogg Vorbis");
    assert_right(&["sound.play(\"coin.ogg\")\n", "sound.play(\"coin\")\n"]);
}

/// `refused_output` (`microphone.rs:218`), by `plays_an_output` (`platform/pulse.rs:131`).
#[test]
fn loudspeaker_opened_as_a_microphone_is_a_fault() {
    assert_refused("microphone.open({ device = \"alsa_output.pci.analog-stereo.monitor\" })\n", "a loudspeaker");
    assert_right(&["microphone.open({ device = \"alsa_input.usb\" })\n", "microphone.open()\n"]);
}

/// `say` (`platform/mod.rs:1061`) refuses `\n` and `\r`.
#[test]
fn several_commands_in_one_say_are_a_fault() {
    assert_refused("sys.call(\"say\", \"bar\", \"emit a\\nemit b\")\n", "holds several lines");
    assert_refused("sys.call(\"say\", \"bar\", [[emit a\nemit b]])\n", "call it once for each");
    assert_right(&[
        "sys.call(\"say\", \"bar\", \"emit a\")\n",
        // A backslash, then the letter `n`: one line.
        "sys.call(\"say\", \"bar\", \"text a\\\\name\")\n",
    ]);
}

/// `input_of` (`platform/video.rs:650`) and `image … = file` (`language/compiler.rs:4423`) read a file.
#[test]
fn address_instead_of_a_file_is_a_fault() {
    assert_refused("sys.call(\"video.open\", \"https://example.org/a.mp4\", 64, 36)\n", "is an address");
    assert_right(&["sys.call(\"video.open\", \"/home/me/a.mp4\", 64, 36)\n"]);
    let scene = |path: &str| format!("scene Demo {{\n    image pic = file \"{path}\", 24, 24\n}}\n");
    let findings = check(&[("s.plm", &scene("https://example.org/a.png"))]);
    let [one] = findings.as_slice() else { panic!("one fault: {findings:?}") };
    assert_eq!((one.doubt, one.path.as_str(), one.line), (false, "s.plm", 2));
    assert_eq!(check(&[("s.plm", &scene("art/a.png"))]), []);
}

/// `lua_to_value` (`logic_luau.rs:644`) makes `nil` of a function, and of a table past the sixth.
#[test]
fn value_that_no_event_carries_is_a_fault() {
    assert_refused("emit(\"go\", { f = function() end })\n", "is sent with a function");
    assert_refused("emit(\"go\", { { { { { { { 1 } } } } } } })\n", "a table inside six others");
    assert_right(&["emit(\"go\", { { { { { { 1 } } } } } })\n", "emit(\"go\", { f = call(function() end) })\n"]);
}

/// The engine says nothing (`docs/11-language-reference.md:362`, `docs/10-luau-logic.md:621`): only asked.
#[test]
fn event_sent_without_all_that_it_carries_is_asked_about() {
    let with = |declared: &str, logic: &str| {
        check(&[("s.plm", &format!("scene Demo {{\n    {declared}\n}}\n")), ("s.luau", logic)])
    };
    let moved = "event moved(x, y)";
    assert_asked(&with(moved, "emit(\"moved\", { x = 1 })\n"), "s.luau", 1, "without `y`");
    assert_asked(&with(moved, "emit(\"moved\", { 1 })\n"), "s.luau", 1, "without `y`");
    assert_asked(&with(moved, "emit(\"moved\")\n"), "s.luau", 1, "without `x`, `y`");
    assert_asked(&with("event go(x, y) ->", "emit(\"go\", { x = 3 })\n"), "s.luau", 1, "without `y`");
    for logic in [
        "emit(\"moved\", { x = 1, y = 2 })\n",
        "emit(\"moved\", { 1, 2 })\n",
        "emit(\"moved\", { place() })\n",
        "emit(\"moved\", { [key] = 1 })\n",
        "emit(\"moved\", place)\n",
        "emit(\"moved\", 4)\n",
        "emit(\"other\")\n",
    ] {
        assert_eq!(with(moved, logic), [], "{logic}");
    }
    assert_eq!(with("event moved", "emit(\"moved\")\n"), []);
    // Two events of this name: the one that asks for less is enough.
    assert_eq!(with("event moved(x, y)\n    event moved(x)", "emit(\"moved\", { x = 1 })\n"), []);
}

#[test]
fn text_kept_under_a_name_is_told_at_each_call() {
    let findings = said("local NAME = \"../a.json\"\nsys.ask(\"files.read\", NAME)\nsys.ask(\"files.read\", NAME)\n");
    let lines: Vec<(bool, usize)> = findings.iter().map(|one| (one.doubt, one.line)).collect();
    assert_eq!(lines, [(false, 2), (false, 3)]);
}

#[test]
fn a_long_text_has_no_escape() {
    assert_right(&[
        "sys.call(\"say\", \"t\", [[emit C:\\new]])",
        "sys.call(\"say\", \"t\", [==[emit C:\\new]==])",
        "local line = [[emit C:\\new]]\nsys.call(\"say\", \"t\", line)",
        "sys.call(\"say\", \"t\", [[emit C:\\new ]] .. \"now\")",
        // Its first line end is not part of it.
        "sys.call(\"say\", \"t\", [[\nemit x]])",
    ]);
    assert_refused("sys.call(\"say\", \"t\", [[emit x\nemit y]])", "line");
    assert_refused("sys.call(\"say\", \"t\", \"emit C:\\new\")", "line");
}
