//! `docs/naming.md`: its TOML blocks are loaded as they are written, and each rule of the starting
//! configuration has a faulty case and a correct case (and one exception), so the documentation cannot become wrong.

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::rules::{Context, active_rules, check_file};

/// The TOML blocks of the document, joined.
fn blocks() -> String {
    let document = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/naming.md")).unwrap();
    let mut toml = String::new();
    let mut inside = false;
    for line in document.lines() {
        if line.starts_with("```toml") {
            inside = true;
        } else if line.starts_with("```") {
            inside = false;
        } else if inside {
            toml.push_str(line);
            toml.push('\n');
        }
    }
    toml
}

/// `(line, message)` of the faults of `rule` in `text`, read as the file `path`.
fn faults(rule: &str, path: &str, text: &str) -> Vec<(usize, String)> {
    let configuration = Configuration::parse(&blocks()).unwrap();
    let names = configuration.names();
    let mut rules = active_rules(&configuration);
    rules.retain(|active| active.name() == rule);
    assert_eq!(rules.len(), 1, "no rule {rule} in docs/naming.md");
    let mut found = check_file(path, text, &rules, Context { known_rules: &names, references: &[] });
    found.sort();
    found.into_iter().map(|finding| (finding.line, finding.message)).collect()
}

fn fault(line: usize, message: &str) -> (usize, String) {
    (line, message.to_owned())
}

#[test]
fn every_rule_of_the_document_is_in_report_mode() {
    let configuration = Configuration::parse(&blocks()).unwrap();
    assert_eq!(configuration.rules().count(), 15);
    assert!(configuration.rules().all(|rule| rule.report && rule.enabled));
}

#[test]
fn let_of_a_written_value_is_upper_case() {
    let text = "let page_height = 12\nlet PAGE_WIDTH = 12\nlet gap = 250ms\nlet GAP = 250ms\nlet tint = #ff00aa\nlet title = \"Menu\"\nlet size = 13.5 * scale\n";
    assert_eq!(
        faults("naming-let-value", "a.plm", text),
        [
            fault(1, "let of a written value: UPPER_CASE: `page_height` (proposed `PAGE_HEIGHT`)"),
            fault(3, "let of a written value: UPPER_CASE: `gap` (proposed `GAP`)"),
            fault(5, "let of a written value: UPPER_CASE: `tint` (proposed `TINT`)"),
            fault(6, "let of a written value: UPPER_CASE: `title` (proposed `TITLE`)"),
        ]
    );
}

#[test]
fn let_that_is_worked_out_is_camel_or_upper_case() {
    let text = "let page_height = 13.5 * scale\nlet pageHeight = 13.5 * scale\nlet PAGE_H = base + 1\nlet edge_color = rgb(1, 2, 3)\nlet shown = not open\nlet side = 12\nlet side_two = -x\nlet bar_h = (a + b)\n";
    assert_eq!(
        faults("naming-let-computed", "a.plm", text),
        [
            fault(1, "let that is worked out: camelCase or UPPER_CASE: `page_height` (proposed `pageHeight`)"),
            fault(4, "let that is worked out: camelCase or UPPER_CASE: `edge_color` (proposed `edgeColor`)"),
            fault(7, "let that is worked out: camelCase or UPPER_CASE: `side_two` (proposed `sideTwo`)"),
            fault(8, "let that is worked out: camelCase or UPPER_CASE: `bar_h` (proposed `barH`)"),
        ]
    );
}

#[test]
fn declarations_of_the_scene_are_camel_case_or_pascal_case() {
    let camel = "prop heard_late = 0 ~linger\nfact toastSaved = false\ntext net.dns = \"\"\nevent hide\nmodel O {\npage settings \"Settings\" {\nspring gum_soft = 1, 2\n}\n}\n";
    assert_eq!(
        faults("naming-plm-camel", "a.plm", camel),
        [
            fault(1, "name declared by the scene: camelCase: `heard_late` (proposed `heardLate`)"),
            fault(5, "name declared by the scene: camelCase: `O` (proposed `o`)"),
            fault(7, "name declared by the scene: camelCase: `gum_soft` (proposed `gumSoft`)"),
        ]
    );
    let pascal = "part LinkFields {\nlibrary notifications_ui {\ncomponent Glyph(a: text) {\ncomponent count_ring(frac: number) {\n// component bad_one\n}\n}\n}\n}\n";
    assert_eq!(
        faults("naming-plm-pascal", "a.plm", pascal),
        [
            fault(2, "part, library and component: PascalCase: `notifications_ui` (proposed `NotificationsUi`)"),
            fault(4, "part, library and component: PascalCase: `count_ring` (proposed `CountRing`)"),
        ]
    );
}

#[test]
fn booleans_of_the_scene_have_a_prefix() {
    assert_eq!(
        faults(
            "naming-bool-fact",
            "a.plm",
            "fact open = true\nfact isOpen = false\nfact count = 0\nfact has_focus = true\n"
        ),
        [
            fault(1, "boolean: prefix is, has, can or should: `open`"),
            fault(4, "boolean: prefix is, has, can or should: `has_focus` (proposed `hasFocus`)"),
        ]
    );
    assert_eq!(
        faults(
            "naming-bool-typed",
            "a.plm",
            "component Bloom(shown: bool, isOpen: bool, cx: number) {\n    model O { done: bool }\n}\n"
        ),
        [
            fault(1, "boolean: prefix is, has, can or should: `shown`"),
            fault(2, "boolean: prefix is, has, can or should: `done`")
        ]
    );
}

#[test]
fn luau_variables_and_functions_are_camel_case() {
    let text = "local open_card = 1\nlocal openCard = 1\nlocal Notices = require(\"x\")\nlocal function keep_running() end\nfunction Wifi:_secure_ssid(ssid) end\nfunction Fake:init(host) end\nfunction Class.__index() end\n";
    assert_eq!(
        faults("naming-luau-variable", "a.luau", text),
        [fault(1, "variable: camelCase: `open_card` (proposed `openCard`)")]
    );
    assert_eq!(
        faults("naming-luau-function", "a.luau", text),
        [
            fault(4, "function: camelCase: `keep_running` (proposed `keepRunning`)"),
            fault(5, "function: camelCase: `_secure_ssid` (proposed `_secureSsid`)"),
        ]
    );
}

#[test]
fn luau_constants_are_upper_case_or_camel_case() {
    let text = "local MAX_ROWS = 5\nlocal Max_Rows = 5\nlocal MaxRows = \"a\"\nlocal ROWS = { 1 }\n    local Inner = 1\nlocal LIMIT = 5 + x\n";
    assert_eq!(
        faults("naming-luau-constant", "a.luau", text),
        [
            fault(2, "constant: UPPER_CASE or camelCase: `Max_Rows`"),
            fault(3, "constant: UPPER_CASE or camelCase: `MaxRows` (proposed `MAX_ROWS`)")
        ]
    );
}

#[test]
fn luau_classes_and_types_are_pascal_case() {
    let text = "local Feature = Class(\"F\")\nlocal link_feature = setmetatable({}, Base)\nlocal Fine = setmetatable({}, Base)\nFine.__index = Fine\nwifi_class.__index = wifi_class\n    local x = setmetatable({}, self)\ntype pleamar_pad = { a: number }\nexport type PleamarHow = number\nlocal t = { __index = store }\n";
    assert_eq!(
        faults("naming-luau-class", "a.luau", text),
        [fault(2, "class: PascalCase: `link_feature` (proposed `LinkFeature`)")]
    );
    assert_eq!(
        faults("naming-luau-class-index", "a.luau", text),
        [fault(5, "class: PascalCase: `wifi_class` (proposed `WifiClass`)")]
    );
    assert_eq!(
        faults("naming-luau-type", "a.luau", text),
        [fault(7, "type: PascalCase: `pleamar_pad` (proposed `PleamarPad`)")]
    );
}

#[test]
fn luau_booleans_have_a_prefix() {
    assert_eq!(
        faults(
            "naming-luau-bool",
            "a.luau",
            "local ready = true\nlocal isReady = false\nlocal count = 0\n    local has_name = true\n"
        ),
        [
            fault(1, "boolean: prefix is, has, can or should: `ready`"),
            fault(4, "boolean: prefix is, has, can or should: `has_name` (proposed `hasName`)"),
        ]
    );
}

#[test]
fn abbreviations_are_found_in_both_languages() {
    let plm =
        "let btn_width = 1\nlet button_width = 1\nlet fs_xl = 2\nlet panel_x = 1\nfact bg = 1\nprop pg_next = 0\n";
    assert_eq!(
        faults("abbreviation-plm", "a.plm", plm),
        [
            fault(1, "abbreviation: write whole words: `btn_width` (proposed `button_width`)"),
            fault(3, "abbreviation: write whole words: `fs_xl`"),
            fault(5, "abbreviation: write whole words: `bg` (proposed `background`)"),
            fault(6, "abbreviation: write whole words: `pg_next`"),
        ]
    );
    let luau = "local cfg = 1\nlocal function msgOf() end\nfunction Feature:valOf() end\nlocal id = 1\nlocal buttonWidth = 1\ntype Cfg = number\n";
    assert_eq!(
        faults("abbreviation-luau", "a.luau", luau),
        [
            fault(1, "abbreviation: write whole words: `cfg` (proposed `configuration`)"),
            fault(2, "abbreviation: write whole words: `msgOf` (proposed `messageOf`)"),
            fault(3, "abbreviation: write whole words: `valOf` (proposed `valueOf`)"),
            fault(4, "abbreviation: write whole words: `id` (proposed `identifier`)"),
            fault(6, "abbreviation: write whole words: `Cfg` (proposed `Configuration`)"),
        ]
    );
}

#[test]
fn an_exception_silences_a_naming_fault() {
    let text = "// pleamar-lint: allow naming-plm-camel -- the engine wants this name\nprop heard_late = 0\n";
    assert_eq!(faults("naming-plm-camel", "a.plm", text), []);
    let luau = "local open_card = 1 -- pleamar-lint: allow naming-luau-variable -- imposed by the host\n";
    assert_eq!(faults("naming-luau-variable", "a.luau", luau), []);
}

#[test]
fn the_name_of_each_naming_message_is_read_back_with_and_without_a_proposal() {
    use pleamar_lint::model::rules::read_naming_message;
    let cases = [
        ("naming-plm-camel", "a.plm", "prop heard_late = 0\n", "heard_late", Some("heardLate")),
        ("naming-plm-camel", "a.plm", "prop Mixed_case = 0\n", "Mixed_case", None),
        ("abbreviation-plm", "a.plm", "let btn_width = 1\n", "btn_width", Some("button_width")),
        ("abbreviation-plm", "a.plm", "let fs_xl = 2\n", "fs_xl", None),
        ("abbreviation-luau", "a.luau", "local cfg = 1\n", "cfg", Some("configuration")),
        ("abbreviation-luau", "a.luau", "local fs_xl = 1\n", "fs_xl", None),
        ("naming-luau-variable", "a.luau", "local open_card = 1\n", "open_card", Some("openCard")),
        ("naming-luau-variable", "a.luau", "local open_Card = 1\n", "open_Card", None),
    ];
    for (rule, path, text, name, proposed) in cases {
        let found = faults(rule, path, text);
        let (_, message) = found.first().unwrap_or_else(|| panic!("{rule}: no fault in {text:?}"));
        assert_eq!(
            read_naming_message(message),
            Some((name.to_owned(), proposed.map(str::to_owned))),
            "{rule}: {message}"
        );
    }
}

#[test]
fn every_declaration_of_the_language_and_every_spelling_of_a_number_is_read() {
    let lines = |rule: &str, path: &str, text: &str| -> Vec<usize> {
        faults(rule, path, text).into_iter().map(|(line, _)| line).collect()
    };
    let declared = "pose eye_size = 1\ngesture nod_once asked { }\nposture sit_down while true { }\nlayer face_mood { }\nmeasure mail_page\nwindows win_list max 2\npages all_settings { }\nimage mail_pic = html from body\nfigure top_hat = file \"hat.svg\"\nshader sky_blue = file \"sky.wgsl\"\nprop été_max = 1\nservice network as my_net { online: bool }\nimage mail_pic { }\nfigure top_hat { }\nshader sky_blue { }\n";
    assert_eq!(lines("naming-plm-camel", "a.plm", declared), (1..=12).collect::<Vec<_>>());
    let short = "pose btn = 1\nfigure img = file \"a.svg\"\nlayer bg { }\nservice network as msg { online: bool }\n";
    assert_eq!(lines("abbreviation-plm", "a.plm", short), [1, 2, 3, 4]);
    assert_eq!(lines("naming-let-value", "a.plm", "let gap_a = .7\nlet gap_b = -.7px\nlet été_max = 2s\n"), [1, 2, 3]);
    assert_eq!(lines("naming-let-computed", "a.plm", "let gap_a = .7 * scale\nlet été_max = base\n"), [1, 2]);
    assert_eq!(lines("naming-luau-variable", "a.luau", "const page_width = .7\n"), [1]);
    assert_eq!(lines("naming-luau-function", "a.luau", "const function open_page() end\n"), [1]);
    assert_eq!(lines("naming-luau-constant", "a.luau", "const Max_size = .7\n"), [1]);
    assert_eq!(lines("naming-luau-class", "a.luau", "const page_view = setmetatable({}, nil)\n"), [1]);
    assert_eq!(lines("naming-luau-bool", "a.luau", "const ready = true\n"), [1]);
    assert_eq!(lines("abbreviation-luau", "a.luau", "const btn = 1\n"), [1]);
}
