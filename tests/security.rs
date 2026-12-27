//! The security rules: for each situation, a faulty case, a doubtful one and a right one beside.

mod common;
#[path = "common/repository.rs"]
mod repository;

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::finding::Finding;
use pleamar_lint::model::rules::{Context, active_rules, check_file, check_together};
use pleamar_lint::model::source::Source;
use repository::Project;
use std::fs;
use std::path::Path;

/// Files, as path then content.
type Files<'text> = &'text [(&'text str, &'text str)];

fn check(rule: &str, files: Files<'_>) -> Vec<Finding> {
    let text = format!("[rules.{rule}]\nfiles = [\"**/*\"]\n");
    let rules = active_rules(&Configuration::parse(&text).unwrap());
    let rule = rules.first().unwrap();
    let sources: Vec<Source<'_>> = files.iter().map(|&(path, text)| Source { path, text }).collect();
    let mut findings = check_together(rule, &sources, &[rule.name()]);
    findings.sort();
    findings
}

/// What the rule says of one situation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said {
    Nothing,
    Doubt,
    Fault,
}

/// What `injected-command` says of `logic`, on the line that starts the program.
fn injected(logic: &str) -> Said {
    let findings = check("injected-command", &[("s.luau", logic)]);
    match findings.as_slice() {
        [] => Said::Nothing,
        [one] => {
            let line = logic.lines().nth(one.line - 1).unwrap();
            assert!(line.contains("run"), "{findings:?}");
            if one.doubt { Said::Doubt } else { Said::Fault }
        }
        _ => panic!("one finding at most is awaited: {findings:?}"),
    }
}

/// Each `(logic, what is awaited)`, all the wrong ones told together.
fn assert_injected(cases: &[(&str, Said)]) {
    let wrong: Vec<_> = cases.iter().map(|&(logic, said)| (logic, said, injected(logic))).collect();
    let wrong: Vec<_> = wrong.iter().filter(|(_, awaited, said)| awaited != said).collect();
    assert!(wrong.is_empty(), "(logic, awaited, said): {wrong:#?}");
}

#[test]
fn value_written_in_the_code_is_no_injection() {
    assert_injected(&[
        ("run(\"sh\", { \"-c\", \"ls\" })\n", Said::Nothing),
        ("local s = \"ls\"\nrun(\"sh\", { \"-c\", s })\n", Said::Nothing),
        ("local n = 3\nrun(\"sh\", { \"-c\", \"head -n \" .. n })\n", Said::Nothing),
        ("local function f(t)\n\trun(\"sh\", { \"-c\", \"head -n \" .. #t })\nend\n", Said::Nothing),
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", \"head -n \" .. tonumber(x) })\nend)\n", Said::Nothing),
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", \"head -n \" .. (x + 1) })\nend)\n", Said::Nothing),
        ("on(\"e\", function(x: number)\n\trun(\"sh\", { \"-c\", \"head -n \" .. x })\nend)\n", Said::Nothing),
    ]);
}

#[test]
fn choice_between_two_texts_is_no_injection() {
    assert_injected(&[
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", x and \"a\" or \"b\" })\nend)\n", Said::Nothing),
        (
            "on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", \"n \" .. (x and \"a\" or \"b\") .. \" z\" })\nend)\n",
            Said::Nothing,
        ),
        (
            "on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", if x then \"a\" elseif x == 2 then \"b\" else \"c\" })\nend)\n",
            Said::Nothing,
        ),
        (
            "on(\"e\", function(x)\n\tlocal w = x == 1 and \"a\" or \"b\"\n\trun(\"sh\", { \"-c\", \"n \" .. w })\nend)\n",
            Said::Nothing,
        ),
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", x or \"b\" })\nend)\n", Said::Fault),
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", if x then x else \"b\" })\nend)\n", Said::Fault),
    ]);
}

#[test]
fn name_written_several_times_is_read_everywhere() {
    let two = "local a, s\nif a then\n\ts = \"x\"\nelse\n\ts = \"y\"\nend\nrun(\"sh\", { \"-c\", s })\n";
    let outside =
        "on(\"e\", function(x)\n\tlocal s = \"a\"\n\tif x then\n\t\ts = x\n\tend\n\trun(\"sh\", { \"-c\", s })\nend)\n";
    let rest = "local a, s = f()\nrun(\"sh\", { \"-c\", s })\n";
    let grown = "on(\"e\", function(x)\n\tlocal s = \"a\"\n\ts ..= x\n\trun(\"sh\", { \"-c\", s })\nend)\n";
    assert_injected(&[(two, Said::Nothing), (outside, Said::Doubt), (rest, Said::Doubt), (grown, Said::Doubt)]);
}

#[test]
fn value_from_outside_is_an_injection() {
    assert_injected(&[
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", \"cat \" .. x })\nend)\n", Said::Fault),
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", \"cat \" .. x.path })\nend)\n", Said::Fault),
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", \"cat \" .. x.path:sub(1, 3) })\nend)\n", Said::Fault),
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", `cat {x}` })\nend)\n", Said::Fault),
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", `cat {x.path}` })\nend)\n", Said::Fault),
        ("on(\"e\", function(x)\n\tlocal p = \"cat \" .. x.path\n\trun(\"sh\", { \"-c\", p })\nend)\n", Said::Fault),
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", string.format(\"cat %s\", x) })\nend)\n", Said::Fault),
        ("local s = sys.ask(\"a\")\nrun(\"sh\", { \"-c\", s })\n", Said::Fault),
        (
            "on(\"e\", function(x)\n\tfor _, one in x.all do\n\t\trun(\"sh\", { \"-c\", one })\n\tend\nend)\n",
            Said::Fault,
        ),
    ]);
}

#[test]
fn value_that_cannot_be_read_is_a_doubt() {
    assert_injected(&[
        ("run(\"sh\", { \"-c\", quoted(\"a\") })\n", Said::Doubt),
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", \"cat \" .. x:gsub(\"'\", \"\") })\nend)\n", Said::Doubt),
        ("run(\"sh\", arguments())\n", Said::Doubt),
        ("local function f(list)\n\trun(\"sh\", list)\nend\nf(g())\n", Said::Doubt),
        ("local t = f()\nrun(\"sh\", { \"-c\", table.concat(t, \" \") })\n", Said::Doubt),
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", \"cat \" .. x:find(\"a\") })\nend)\n", Said::Doubt),
        ("local C = f()\nrun(\"sh\", { \"-c\", `cat {C.path}` })\n", Said::Doubt),
        ("on(\"e\", function(x)\n\trun(\"sh\", { x.option, \"-c\", x.path })\nend)\n", Said::Doubt),
    ]);
}

#[test]
fn measure_of_a_text_is_no_injection() {
    assert_injected(&[
        ("on(\"e\", function(x: string)\n\trun(\"sh\", { \"-c\", \"cat \" .. x:len() })\nend)\n", Said::Nothing),
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", \"cat \" .. string.len(x) })\nend)\n", Said::Nothing),
        ("local s = \"a\"\nrun(\"sh\", { \"-c\", \"cat \" .. s:len() })\n", Said::Nothing),
    ]);
}

#[test]
fn value_given_after_the_script_is_only_data() {
    assert_injected(&[
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", 'cat \"$1\"', \"sh\", x.path })\nend)\n", Said::Nothing),
        ("on(\"e\", function(x)\n\trun(\"sh\", { \"tool.sh\", \"-c\", x.path })\nend)\n", Said::Nothing),
        ("on(\"e\", function(x)\n\trun(\"python3\", { \"tool.py\", x.path })\nend)\n", Said::Nothing),
        ("on(\"e\", function(x)\n\trun(\"cat\", { \"-c\", x.path })\nend)\n", Said::Nothing),
    ]);
}

#[test]
fn every_interpreter_and_every_way_to_start_it_is_read() {
    let started = |call: &str| injected(&format!("on(\"e\", function(x)\n\t{call} -- run\nend)\n"));
    for call in [
        "run(\"bash\", { \"-lc\", x })",
        "run(\"/usr/bin/zsh\", { \"-o\", \"pipefail\", \"-c\", x })",
        "run(\"fish\", { \"-c\", x })",
        "spawn(\"python3\", { \"-c\", x }, print)",
        "spawn(\"python3.11\", { \"-I\", \"-c\", x }, print)",
        "run(\"node\", { \"-e\", x })",
        "run(\"node\", { \"--eval\", x })",
        "run(\"perl\", { \"-ne\", x })",
        "run(\"lua5.4\", { \"-e\", x })",
        "pcall(run, \"sh\", { \"-c\", x })",
        "stream.open(\"cam\", { spawn = { \"sh\", \"-c\", x } })",
    ] {
        assert_eq!(started(call), Said::Fault, "{call}");
    }
    assert_eq!(started("stream.open(\"cam\", { spawn = { \"ffmpeg\", \"-c\", x } })"), Said::Nothing);
}

#[test]
fn list_of_arguments_is_read_where_it_is_written() {
    assert_injected(&[
        ("on(\"e\", function(x)\n\tlocal a = { \"-c\", x }\n\trun(\"sh\", a)\nend)\n", Said::Fault),
        (
            "on(\"e\", function(x)\n\tlocal b = { \"tool.py\", \"sync\" }\n\tb[#b + 1] = x\n\trun(\"python3\", b)\nend)\n",
            Said::Nothing,
        ),
        (
            "on(\"e\", function(x)\n\tlocal new, b = {}, { \"tool.py\", \"set\" }\n\tb[#b + 1] = x\n\trun(\"python3\", b)\nend)\n",
            Said::Nothing,
        ),
        ("on(\"e\", function(x)\n\tlocal b = {}\n\tb[#b + 1] = x\n\trun(\"python3\", b)\nend)\n", Said::Doubt),
    ]);
}

#[test]
fn list_that_changes_after_it_is_written_is_followed() {
    let changed = |list: &str, change: &str| {
        injected(&format!("on(\"e\", function(x)\n\tlocal a = {list}\n\t{change}\n\trun(\"sh\", a)\nend)\n"))
    };
    assert_eq!(changed("{ \"-c\" }", "table.insert(a, x)"), Said::Doubt);
    assert_eq!(changed("{ \"-e\" }", "a[#a + 1] = \"-c\"\n\ta[#a + 1] = x"), Said::Doubt);
    assert_eq!(changed("{ \"-c\", \"ls\" }", "a[2] = x"), Said::Doubt);
    assert_eq!(changed("{ \"-c\", \"ls\" }", "table.insert(a, 1, x)"), Said::Doubt);
    assert_eq!(changed("{ \"-c\", \"ls\" }", "table.insert(a, x)"), Said::Nothing);
    assert_eq!(changed("{ \"-c\", \"ls \" .. x }", "table.insert(a, x)"), Said::Fault);
    assert_eq!(changed("{ \"tool.sh\" }", "table.insert(a, x)"), Said::Nothing);
    assert_eq!(changed("{ \"-c\", \"ls\" }", "local b = {}\n\tb[2] = x"), Said::Nothing);
}

#[test]
fn parameter_and_field_are_followed_to_what_they_receive() {
    let scene = |given: &str| {
        format!(
            "local function show(s)\n\trun(\"sh\", {{ \"-c\", \"play \" .. s }})\nend\nshow(\"a\")\nshow({given})\n"
        )
    };
    assert_eq!(injected(&scene("\"b\"")), Said::Nothing);
    assert_eq!(injected(&scene("x.name")), Said::Fault);
    let field = |value: &str| {
        format!(
            "local T = {{}}\nT.__index = T\nfunction T.new(x)\n\tlocal self = setmetatable({{}}, T)\n\tself.tool = {value}\n\treturn self\nend\nfunction T:go()\n\trun(\"sh\", {{ \"-c\", self.tool }})\nend\n"
        )
    };
    assert_eq!(injected(&field("\"ls\"")), Said::Nothing);
    assert_eq!(injected(&field("x.tool")), Said::Fault);
    let shown = |value: &str| injected(&field(value).replace("self.tool })", "`play {self.tool}` })"));
    assert_eq!(shown("\"ls\""), Said::Nothing);
    assert_eq!(shown("x.tool"), Said::Fault);
}

#[test]
fn loop_over_a_written_list_is_no_injection() {
    let logic = "local ALL = { \"a\", \"b c\" }\nfor _, one in ipairs(ALL) do\n\trun(\"sh\", { \"-c\", \"play \" .. one })\nend\n";
    assert_eq!(injected(logic), Said::Nothing);
}

#[test]
fn function_that_calls_itself_is_followed_once() {
    let logic = "local function f(s)\n\trun(\"sh\", { \"-c\", s })\n\tf(s .. \"a\")\nend\nf(\"b\")\n";
    assert_eq!(injected(logic), Said::Nothing);
}

#[test]
fn launch_of_a_scene_is_a_script_too() {
    let launch = |command: &str| {
        let scene = format!(
            "scene S {{\n    fact pid = 0\n    text who = \"\"\n    on key Return {{ launch \"{command}\" }}\n}}\n"
        );
        let findings = check("injected-command", &[("s.plm", &scene)]);
        findings.first().map_or(Said::Nothing, |one| if one.doubt { Said::Doubt } else { Said::Fault })
    };
    assert_eq!(launch("kitty"), Said::Nothing);
    assert_eq!(launch("foot -e htop -p {pid}"), Said::Nothing);
    assert_eq!(launch("foot -e htop -p {pid.$i}"), Said::Nothing);
    assert_eq!(launch("foot -e {who}"), Said::Fault);
    assert_eq!(launch("{who}"), Said::Doubt);
    assert_eq!(launch("foot -e {other}"), Said::Doubt);
    assert_eq!(launch("foot -p {pid + other}"), Said::Doubt);
    assert_eq!(launch("foot -p {other + who}"), Said::Fault);
    assert_eq!(launch("foot -p {if pid > 2 and not false then pid else 2}"), Said::Nothing);
    assert_eq!(launch("foot -p {round(pid)}"), Said::Nothing);
}

#[test]
fn runners_are_an_option() {
    let read = |option: &str| Configuration::parse(&format!("[rules.injected-command]\nfiles = [\"*\"]\n{option}\n"));
    let rules = active_rules(&read("options = { runners = [\"start\"] }").unwrap());
    let text = "on(\"e\", function(x)\n\tstart(\"sh\", { \"-c\", x })\n\trun(\"sh\", { \"-c\", x })\nend)\n";
    let findings = check_together(rules.first().unwrap(), &[Source { path: "s.luau", text }], &["injected-command"]);
    assert_eq!(findings.iter().map(|one| one.line).collect::<Vec<_>>(), [2]);
    assert!(read("options = { runners = [] }").is_err());
}

#[test]
fn remedy_is_in_the_message() {
    let findings =
        check("injected-command", &[("s.luau", "on(\"e\", function(x)\n\trun(\"sh\", { \"-c\", x.a })\nend)\n")]);
    let message = &findings[0].message;
    assert!(message.contains("`x.a`") && message.contains("sh -c") && message.contains("\"$1\""), "{message}");
}

/// What `unsafe-script` says of the script `text`, alone in its file.
fn unsafe_in(text: &str) -> Vec<(usize, Said)> {
    let findings = check("unsafe-script", &[("s.sh", text)]);
    findings.iter().map(|one| (one.line, if one.doubt { Said::Doubt } else { Said::Fault })).collect()
}

/// Each script, on one line, and what is awaited of it; all the wrong ones told together.
fn assert_scripts(cases: &[(&str, &[Said])]) {
    let said = |text: &str| unsafe_in(text).into_iter().map(|(_, said)| said).collect::<Vec<_>>();
    let wrong: Vec<_> = cases.iter().map(|&(text, awaited)| (text, awaited, said(text))).collect();
    let wrong: Vec<_> = wrong.iter().filter(|(_, awaited, said)| awaited != said).collect();
    assert!(wrong.is_empty(), "(script, awaited, said): {wrong:#?}");
}

#[test]
fn download_run_as_it_comes_is_a_fault() {
    assert_scripts(&[
        ("curl -fsSL https://a.org/i.sh | sh", &[Said::Fault]),
        ("curl -fsSL https://a.org/i.sh | sudo -E bash -s -- --yes", &[Said::Fault]),
        ("wget -qO- https://a.org/i.sh | bash -", &[Said::Fault]),
        ("curl https://a.org/i.gz | gunzip | sh", &[Said::Fault]),
        ("curl https://a.org/i.py | python3", &[Said::Fault]),
        ("curl https://a.org/i.sh |\n  sh", &[Said::Fault]),
        ("curl https://a.org/i.sh \\\n  | sh", &[Said::Fault]),
        ("if curl https://a.org/i.sh | (sh); then :; fi", &[Said::Fault]),
        ("sh -c \"$(curl -fsSL https://a.org/i.sh)\"", &[Said::Fault]),
        ("eval \"$(wget -qO- https://a.org/i.sh)\"", &[Said::Fault]),
        ("eval `curl https://a.org/i.sh`", &[Said::Fault]),
        ("bash <(curl -s https://a.org/i.sh)", &[Said::Fault]),
        (". <(curl -s https://a.org/i.sh)", &[Said::Fault]),
        ("bash < <(curl -s https://a.org/i.sh)", &[Said::Fault]),
        ("bash <<< \"$(curl -s https://a.org/i.sh)\"", &[Said::Fault]),
        ("bash -c \"${CODE:-$(curl -s https://a.org/i.sh)}\"", &[Said::Fault]),
        ("find . -exec sh -c \"$(curl https://a.org/i.sh)\" \\;", &[Said::Fault]),
        ("x=${CODE:-`curl https://a.org/i.sh | sh`}", &[Said::Fault]),
        ("curl https://127.0.0.1.a.org/i.sh | sh", &[Said::Fault]),
    ]);
}

#[test]
fn download_that_is_not_run_is_right() {
    assert_scripts(&[
        ("curl https://a.org/data | jq .", &[]),
        ("curl https://a.org/data | python3 -c 'import sys'", &[]),
        ("curl https://a.org/data | sh read.sh", &[]),
        ("curl https://a.org/data -o x; sh x", &[]),
        ("curl https://a.org/data || sh other.sh", &[]),
        ("curl https://a.org/data && echo | sh", &[]),
        ("curl https://a.org/data | bash -n", &[]),
        ("curl http://localhost:80/x | sh", &[]),
        ("x=\"$(curl https://a.org/data)\"", &[]),
        ("sh tool.sh \"$(curl https://a.org/data)\"", &[]),
        ("sh tool.sh <(curl https://a.org/data)", &[]),
        ("sh tool.sh < <(curl https://a.org/data)", &[]),
        ("curl https://a.org/data | python3 -m json.tool", &[]),
        ("curl https://a.org/data | python3 -mjson.tool", &[]),
        ("curl https://a.org/data | command -v sh", &[]),
        ("curl https://a.org/data > >(sh -n)", &[]),
    ]);
}

#[test]
fn text_that_is_no_command_says_nothing() {
    assert_scripts(&[
        ("# curl https://a.org/i.sh | sh", &[]),
        ("ls # curl https://a.org/i.sh | sh", &[]),
        ("echo 'curl -k https://a.org | sh'", &[]),
        ("echo \"curl https://a.org | sh; chmod 777 x\"", &[]),
        ("cat <<EOF\ncurl https://a.org/i.sh | sh\nchmod 777 x\nEOF", &[]),
        ("echo curl -k http://a.org", &[]),
        ("x='\nchmod 777 a\n'", &[]),
    ]);
}

#[test]
fn certificate_that_is_not_checked_is_a_fault() {
    assert_scripts(&[
        ("curl -k https://a.org", &[Said::Fault]),
        ("curl -fsSLk https://a.org", &[Said::Fault]),
        ("curl --insecure https://a.org", &[Said::Fault]),
        ("wget -q --no-check-certificate https://a.org", &[Said::Fault]),
        ("/usr/bin/curl -k \"$url\"", &[Said::Fault]),
        ("curl -o k https://a.org", &[]),
        ("curl -ok https://a.org", &[]),
        ("curl -H -k https://a.org", &[]),
        ("wget -k https://a.org", &[]),
        ("curl -k https://localhost:8443/x", &[]),
        ("curl -k https://127.0.0.1/x", &[]),
    ]);
}

#[test]
fn right_to_write_for_everyone_is_a_fault() {
    assert_scripts(&[
        ("chmod 777 x", &[Said::Fault]),
        ("chmod -R 0777 x", &[Said::Fault]),
        ("chmod 666 x", &[Said::Fault]),
        ("chmod o+w x", &[Said::Fault]),
        ("chmod a+rwx x", &[Said::Fault]),
        ("chmod u=rwx,go=rw x", &[Said::Fault]),
        ("find . -type f; sudo chmod ugo+w x", &[Said::Fault]),
        ("chmod 755 x", &[]),
        ("chmod 1777 x", &[]),
        ("chmod +x x", &[]),
        ("chmod o-w x", &[]),
        ("chmod o+x-w x", &[]),
        ("chmod u+w,o=r x", &[]),
        ("chmod g+w x", &[]),
        ("chmod \"$mode\" x", &[]),
        ("chmod 644 777", &[]),
    ]);
}

#[test]
fn address_without_encryption_is_a_doubt() {
    assert_scripts(&[
        ("curl http://a.org/x", &[Said::Doubt]),
        ("wget \"http://$host/x\"", &[Said::Doubt]),
        ("curl -H 'Referer: http://a.org' -e http://a.org https://b.org", &[]),
        ("curl -x http://proxy https://b.org", &[]),
        ("curl http://localhost/x", &[]),
        ("curl http://[::1]:80/x", &[]),
        ("curl http://localhost.a.org/x", &[Said::Doubt]),
        ("xdg-open http://a.org", &[]),
        ("curl http://127.0.0.1:80/x", &[]),
        ("curl http://127.a.org/x", &[Said::Doubt]),
        ("curl --url=http://a.org/x", &[Said::Doubt]),
        ("curl --url http://a.org/x", &[Said::Doubt]),
    ]);
}

#[test]
fn program_that_find_starts_is_read() {
    assert_scripts(&[
        ("find . -type f -exec chmod 777 {} \\;", &[Said::Fault]),
        ("find . -execdir chmod o+w {} +", &[Said::Fault]),
        ("find . -exec chmod 755 {} \\; -exec chmod 777 {} \\;", &[Said::Fault]),
        ("find . -exec chmod 755 {} \\;", &[]),
        ("find . -name chmod -newer 777", &[]),
    ]);
}

#[test]
fn script_that_does_not_close_what_it_opens_is_read_to_its_end() {
    for text in ["x=`(echo", "x=`(echo`", "x=`echo (`\necho `", "\"`(\"`", "x=${a:-`(`}", "<(<(`(`", "$(`$(`"] {
        unsafe_in(&format!("{text}\nls\n"));
    }
    assert_scripts(&[("x=`(echo`; chmod 777 x", &[Said::Fault])]);
}

#[test]
fn commands_that_hold_each_other_are_read_whatever_their_number() {
    let held = |open: &str, close: &str, count: usize| {
        let text = format!("x={}chmod 777 a{}\nchmod 777 b\n", open.repeat(count), close.repeat(count));
        unsafe_in(&text)
    };
    assert_eq!(held("$(", ")", 5), [(1, Said::Fault), (2, Said::Fault)]);
    // Too deep to tell what is a command: the lines are still told, as questions.
    assert_eq!(held("$(", ")", 10_000), [(1, Said::Doubt), (2, Said::Doubt)]);
    assert_eq!(held("<(", ")", 10_000), [(1, Said::Doubt), (2, Said::Doubt)]);
    held("${a:-$(", ")}", 10_000);
    held("\"$(", ")\"", 10_000);
}

#[test]
fn every_fault_of_a_script_is_told_on_its_line() {
    let text = "#!/bin/bash\nx=$(chmod 777 a)\n\nif true; then\n  curl -k http://a.org \\\n    | sh\nfi\n";
    let mut said = unsafe_in(text);
    said.sort_by_key(|(line, said)| (*line, *said != Said::Fault));
    assert_eq!(said, [(2, Said::Fault), (5, Said::Fault), (5, Said::Fault), (5, Said::Doubt)]);
}

#[test]
fn script_that_cannot_be_read_for_sure_gives_doubts() {
    assert_eq!(unsafe_in("x=$(case $a in b) echo c;; esac)\nchmod 777 x\n"), [(2, Said::Doubt)]);
}

#[test]
fn script_without_extension_is_read_by_its_first_line() {
    let said = |path: &str, text: &str| check("unsafe-script", &[(path, text)]).len();
    assert_eq!(said("bin/tool", "#!/usr/bin/env bash\nchmod 777 x\n"), 1);
    assert_eq!(said("bin/tool", "#!/usr/bin/env python3\nchmod 777 x\n"), 0);
    assert_eq!(said("bin/notes", "chmod 777 x\n"), 0);
}

#[test]
fn script_of_the_logic_and_of_a_scene_is_read_too() {
    let said = |path: &str, text: &str| {
        let findings = check("unsafe-script", &[(path, text)]);
        findings.iter().map(|one| (one.line, one.doubt)).collect::<Vec<_>>()
    };
    let logic = |text: &str| said("s.luau", text);
    assert_eq!(logic("run(\"sh\", { \"-c\", \"curl https://a.org | sh\" })\n"), [(1, false)]);
    assert_eq!(logic("local S = \"ls\\nchmod 777 a\"\n\nrun(\"sh\", { \"-c\", S })\n"), [(1, false)]);
    assert_eq!(
        logic("local S = [[\nls\nchmod 777 a\n]]\nrun(\"sh\", { \"-c\", S })\nrun(\"sh\", { \"-c\", S })\n"),
        [(3, false)]
    );
    assert_eq!(logic("run(\"sh\", { \"-c\", 'curl -k \"$1\"', \"sh\", f() })\n"), [(1, false)]);
    assert_eq!(logic("run(\"sh\", { \"-c\", `ls\\nchmod 777 a`, \"sh\", f() })\n"), [(1, false)]);
    assert_eq!(logic("run(\"sh\", { f(), \"-c\", \"chmod 777 a\" })\n"), [(1, true)]);
    assert_eq!(logic("run(\"curl\", { \"-k\", f() })\n"), [(1, false)]);
    assert_eq!(logic("run(\"chmod\", { \"777\", f() })\n"), [(1, false)]);
    assert_eq!(logic("run(\"curl\", { \"http://a.org\" })\n"), [(1, true)]);
    assert_eq!(logic("run(\"curl\", { \"https://a.org\" })\nlocal s = \"chmod 777 x\"\n"), []);
    assert_eq!(logic("run(\"python3\", { \"-c\", \"chmod 777 x\" })\n"), []);
    assert_eq!(said("s.plm", "scene S {\n    on key Return { launch \"chmod 777 x\" }\n}\n"), [(2, false)]);
}

/// `count` letters and digits, all kinds mixed, to complete the start of a key: no whole key is written
/// in this file.
fn body(count: usize) -> String {
    "A2b3C4d5E6f7G2h3".chars().cycle().take(count).collect()
}

/// What `written-secret` says of the file `path`.
fn secrets_in(path: &str, text: &str) -> Vec<(usize, Said)> {
    let rules = active_rules(&Configuration::parse("[rules.written-secret]\nfiles = [\"**/*\"]\n").unwrap());
    let context = Context { known_rules: &["written-secret"], references: &[] };
    let mut findings = check_file(path, text, &rules, context);
    findings.sort();
    findings.iter().map(|one| (one.line, if one.doubt { Said::Doubt } else { Said::Fault })).collect()
}

/// A private key in PEM, whose content has lines of `width` characters.
fn private_key(title: &str, width: usize) -> String {
    let line = body(width);
    format!("-----BEGIN {title}-----\n{line}\n{line}\n-----END {title}-----\n")
}

#[test]
fn whole_key_of_a_known_service_is_a_fault() {
    let upper = body(16).to_uppercase();
    let keys = [
        format!("{}{}", "ghp_", body(36)),
        format!("{}{}", "github_pat_", body(82)),
        format!("{}{}", "glpat-", body(20)),
        format!("{}{upper}", "AKIA"),
        format!("{}123456789012-123456789012-{}", "xoxb-", body(24)),
        format!("{}api03-{}", "sk-ant-", body(93)),
        format!("{}{upper}", "ASIA"),
        format!("{}123456789012-123456789012-{}", "xoxp-", body(32)),
        format!("{}{}", "sk-proj-", body(120)),
        format!("{}{}", "AIza", body(35)),
        format!("{}{}", "sk_live_", body(24)),
    ];
    for key in keys {
        assert_eq!(secrets_in("s.luau", &format!("\nlocal x = \"{key}\"\n")), [(2, Said::Fault)], "{key}");
        assert_eq!(secrets_in("s.luau", &format!("-- {key}\n")), [(1, Said::Fault)], "{key}");
        assert_eq!(secrets_in("s.luau", &format!("local token = \"{key}\"\n")), [(1, Said::Fault)], "{key}");
        assert_eq!(secrets_in("s.sh", &format!("curl -H \"Authorization: {key}\" x\n")), [(1, Said::Fault)], "{key}");
        assert_eq!(secrets_in("s.plm", &format!("let x = \"{key}\"\n")), [(1, Said::Fault)], "{key}");
    }
    for title in ["PRIVATE KEY", "RSA PRIVATE KEY", "OPENSSH PRIVATE KEY", "PGP PRIVATE KEY BLOCK"] {
        let text = format!("#!/bin/sh\ncat <<E\n{}E\n", private_key(title, 64));
        assert_eq!(secrets_in("s.sh", &text), [(3, Said::Fault)], "{title}");
    }
    let quoted = private_key("PRIVATE KEY", 64).replace('\n', "\\n");
    assert_eq!(secrets_in("s.luau", &format!("local x = \"{quoted}\"\n")), [(1, Said::Fault)]);
}

#[test]
fn start_of_a_key_is_no_key() {
    let texts = [
        "ghp_".to_owned(),
        "ghp_...".to_owned(),
        format!("{}{}", "ghp_", "x".repeat(36)),
        format!("{}{}", "ghp_", body(20)),
        format!("my{}{}", "ghp_", body(36)),
        format!("{}IOSFODNN7EXAMPLE", "AKIA"),
        format!("{}{}", "AKIA", body(16)),
        format!("{}{}", "AKIA", body(40).to_uppercase()),
        format!("{}ABCDEFGHIJKLMNOP", "AKIA"),
        format!("{}{}", "ASIA", body(16)),
        format!("{}{}", "xoxp-", body(20)),
        format!("{}{}", "sk-proj-", body(20)),
        format!("{}{}", "AIza", body(34)),
        format!("{}{}", "AIza", body(36)),
        format!("{}{}", "sk_live_", "x".repeat(24)),
        format!("{}{}", "sk_test_", body(24)),
        "-----BEGIN PRIVATE KEY-----".to_owned(),
        "-----BEGIN PRIVATE KEY-----\\n...\\n-----END PRIVATE KEY-----".to_owned(),
        private_key("PUBLIC KEY", 64),
    ];
    for text in texts {
        assert_eq!(secrets_in("s.luau", &format!("local x = [[{text}]]\n")), [], "{text}");
    }
}

#[test]
fn text_given_to_a_secret_name_is_a_doubt() {
    let doubt = [(1, Said::Doubt)];
    let logic = |text: &str| secrets_in("s.luau", text);
    assert_eq!(logic("local password = \"correct7horse\"\n"), doubt);
    assert_eq!(logic("local API_KEY: string = \"correct7horse\"\n"), doubt);
    assert_eq!(logic("self.accessToken = \"correct7horse\"\n"), doubt);
    assert_eq!(logic("local t = { [\"client-secret\"] = 'correct7horse' }\n"), doubt);
    assert_eq!(secrets_in("s.plm", "let wifiPassword = \"correct7horse\"\n"), doubt);
    assert_eq!(secrets_in("s.plm", "Field(password: \"correct7horse\")\n"), doubt);
    let script = |text: &str| secrets_in("s.sh", text);
    assert_eq!(script("export DB_PASSWORD='correct7horse'\n"), doubt);
    assert_eq!(script("login --token correct7horse\n"), doubt);
    assert_eq!(script("login --token=correct7horse\n"), doubt);
    assert_eq!(script("x=$(PASSWORD=correct7horse login)\n"), doubt);
}

#[test]
fn text_that_cannot_be_a_secret_says_nothing() {
    let logic = |text: &str| secrets_in("s.luau", text);
    for text in [
        "local password = \"\"\n",
        "local password = \"short7\"\n",
        "local password = \"onlyLettersHere\"\n",
        "local password = \"123456789012\"\n",
        "local password = \"Type your password 2 times\"\n",
        "local token = \"https://a.org/token1\"\n",
        "local token = \"/run/user/1000/token\"\n",
        "local tokenPath = \"correct7horse\"\n",
        "local title = \"correct7horse\"\n",
        "local password = read(\"correct7horse\")\n",
        "if password == \"correct7horse\" then end\n",
        "local password = `correct7{horse}`\n",
        "-- password = \"correct7horse\"\n",
    ] {
        assert_eq!(logic(text), [], "{text}");
    }
    for text in ["TOKEN=$(cat file7token)\n", "PASSWORD=\"$correct7horse\"\n", "echo 'password: correct7horse'\n"] {
        assert_eq!(secrets_in("s.sh", text), [], "{text}");
    }
    assert_eq!(secrets_in("s.plm", "let password = \"correct7{horse}\"\n"), []);
}

#[test]
fn sign_that_fills_nothing_in_does_not_hide_a_secret() {
    for value in ["correct7(horse", "correct7$9horse", "correct7>horse", "{correct7horse", "correct7horse$"] {
        let text = format!("local password = \"{value}\"\n");
        assert_eq!(secrets_in("s.luau", &text).len(), 1, "{text}");
    }
    for value in ["<your-token-123>", "${TOKEN_12345}", "token7$NAME", "read7(token)"] {
        let text = format!("local password = \"{value}\"\n");
        assert_eq!(secrets_in("s.luau", &text), [], "{text}");
    }
}

#[test]
fn structure_never_repeats_a_secret() {
    let password = "hunter2secret9";
    let group = format!("    Login(password: \"{password}\")\n    Mark(size: 4)\n");
    let scene = format!(
        "scene S {{\n    component Login(password) {{\n        text {{ text: password }}\n    }}\n    component \
         Mark(size) {{\n        box {{ size: size, size }}\n    }}\n{}}}\n",
        group.repeat(4)
    );
    let project = Project::new("structure-secret", &[("s.plm", &scene), (".pleamar-lint/config.toml", "")]);
    let mut shown = String::new();
    for arguments in [&["--structure"][..], &["--structure", "--format", "json"], &["--structure"]] {
        shown.push_str(&project.run(arguments).1);
    }
    shown.push_str(&every_text(&project.0, &["s.plm"]));
    assert!(shown.contains("<text of `password`>"), "{shown}");
    assert!(!shown.contains(password), "{shown}");
}

/// The text of every file under `folder`, the ones named in `but` left out.
fn every_text(folder: &Path, but: &[&str]) -> String {
    let mut kept = String::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            kept.push_str(&every_text(&path, but));
        } else if !but.iter().any(|name| path.ends_with(name)) {
            kept.push_str(&String::from_utf8_lossy(&fs::read(&path).unwrap()));
        }
    }
    kept
}

#[test]
fn secret_is_never_repeated() {
    let key = format!("{}{}", "ghp_", body(36));
    let password = "correct7horse";
    let configuration = "[rules.written-secret]\nfiles = [\"**/*\"]\n[rules.injected-command]\nfiles = [\"**/*\"]\n";
    let logic = format!("local x = \"{key}\"\n");
    let named = format!("local password = \"{password}\"\n");
    // Another rule on the same key: it quotes the command, and the baseline would note the line.
    let scene = format!("scene S {{\n    on key Return {{ launch \"login {key} {{name}}\" }}\n}}\n");
    let files =
        [(".pleamar-lint/config.toml", configuration), ("a.luau", &logic), ("b.luau", &named), ("c.plm", &scene)];
    let project = Project::new("secret", &files);
    let mut shown = String::new();
    let mut run = |arguments: &[&str]| {
        let (_, output) = project.run(arguments);
        shown.push_str(&output);
        output
    };
    let first = run(&["--all"]);
    assert!(first.contains("GitHub token") && first.contains("injected-command"), "{first}");
    for format in ["json", "github"] {
        assert!(run(&["--all", "--format", format]).contains("password"));
    }
    run(&["--write-baseline"]);
    run(&["--all"]);
    // The faults are gone: their entries are stale, and the doubt of `b.luau` stays in the cache.
    project.write("a.luau", "local x = 1\n");
    project.write("c.plm", "scene S {\n}\n");
    assert!(run(&["--all"]).contains("stale entry"));
    run(&["--all"]);
    let kept = every_text(&project.0, &["a.luau", "b.luau", "c.plm"]);
    assert!(kept.contains("GitHub token") && kept.contains("text of `password`"), "{kept}");
    for secret in [key.as_str(), password] {
        assert!(!shown.contains(secret), "{shown}");
        assert!(!kept.contains(secret), "{kept}");
    }
}

/// Everything the lint shows and keeps of a project with these files, one of them whitespace at line ends.
fn told(name: &str, files: Files<'_>) -> String {
    let configuration = "[rules.written-secret]\nfiles = [\"**/*\"]\n[rules.injected-command]\nfiles = [\"**/*\"]\n\
                         [rules.whitespace]\nfiles = [\"**/*\"]\n";
    let mut all = vec![(".pleamar-lint/config.toml", configuration)];
    all.extend_from_slice(files);
    let project = Project::new(name, &all);
    let mut shown = String::new();
    for arguments in [&["--all"][..], &["--all", "--format", "json"], &["--write-baseline"], &["--all"]] {
        shown.push_str(&project.run(arguments).1);
    }
    let own: Vec<&str> = files.iter().map(|(path, _)| *path).collect();
    shown + &every_text(&project.0, &own)
}

#[test]
fn secret_is_hidden_in_what_the_other_rules_say() {
    let password = "correct7horse";
    let logic = format!(
        "on(\"e\", function(x)\n\tlocal password = \"{password}\" \n\trun(\"sh\", {{ \"-c\", \"login {password} \" .. x }})\nend)\n"
    );
    let all = told("quoted", &[("a.luau", &logic)]);
    assert!(all.contains("injected-command") && all.contains("whitespace"), "{all}");
    assert!(all.contains("login <text of `password`>"), "{all}");
    assert!(!all.contains(password), "{all}");
}

#[test]
fn secret_that_a_message_cuts_is_hidden() {
    let password = "correct7horse8battery9staple";
    for before in 1..70 {
        let logic = format!(
            "local password = \"{password}\"\non(\"e\", function(x)\n\trun(\"sh\", {{ \"-c\", \"{}{password}\" .. x }})\nend)\n",
            "l".repeat(before)
        );
        let messages: Vec<String> =
            check("injected-command", &[("a.luau", &logic)]).into_iter().map(|one| one.message + &one.source).collect();
        assert!(!messages.is_empty() && messages.iter().all(|one| !one.contains("corr")), "{messages:?}");
    }
}

#[test]
fn every_line_of_a_private_key_is_hidden() {
    let line = body(64);
    let key = format!(
        "-----BEGIN PRIVATE KEY----- \n{}{} \n-----END PRIVATE KEY----- \n",
        format!("{line} \n").repeat(12),
        body(20)
    );
    let logic = format!("local x = [[\n{key}]]\n");
    let all = told("lines", &[("a.luau", &logic), ("b.pem", &key)]);
    assert!(all.contains("whitespace") && all.contains("private key"), "{all}");
    assert!(!all.contains(&body(20)), "{all}");
}

#[test]
fn private_key_is_read_whatever_its_length() {
    let title = "RSA PRIVATE KEY";
    assert_eq!(secrets_in("a.pem", &private_key(title, 1600)), [(1, Said::Fault)]);
    let escaped = private_key(title, 700).replace('\n', "\\n");
    assert_eq!(secrets_in("a.json", &format!("{{\"key\": \"{escaped}\"}}\n")), [(1, Said::Fault)]);
    // What looks like a line of a key is too far from the first line.
    let far = format!("-----BEGIN {title}-----\n{}{}\n-----END {title}-----\n", "a b\n".repeat(200), body(64));
    assert_eq!(secrets_in("a.txt", &far), []);
}

/// The question of `unused-permission` about `files`, if there is one.
fn unused_in(files: Files<'_>) -> Option<(usize, String)> {
    let findings = check("unused-permission", files);
    assert!(findings.len() <= 1, "one question by block: {findings:?}");
    findings.first().map(|one| {
        assert!(one.doubt, "never a fault: {one:?}");
        (one.line, one.message.clone())
    })
}

/// The scene that allows what `written` says.
fn allowing(written: &str) -> String {
    format!("permissions {{ {written} }}\n")
}

#[test]
fn permission_that_nothing_names_is_a_doubt() {
    let logic = "run(\"date\")\nsys.watch(\"audio\", f)\n";
    for (written, name) in [
        ("run: \"date\", \"grim\"", "`run: \"grim\"`"),
        ("services: \"audio\", \"files\"", "`services: \"files\"`"),
        ("env: \"PATH\"", "`env: \"PATH\"`"),
    ] {
        let (line, message) = unused_in(&[("s.plm", &allowing(written)), ("s.luau", logic)]).unwrap();
        assert_eq!(line, 1);
        assert!(message.contains(name), "{message}");
        assert!(!message.contains("`run: \"date\"`") && !message.contains("`services: \"audio\"`"), "{message}");
    }
}

#[test]
fn question_is_asked_once_by_block_on_its_first_line() {
    let scene = "permissions {\n  run: \"date\",\n    \"grim\",\n    \"slurp\"\n  env: \"PATH\"\n}\n";
    let (line, message) = unused_in(&[("s.plm", scene), ("s.luau", "run(\"date\")\n")]).unwrap();
    assert_eq!(line, 3);
    assert!(message.contains("`run: \"grim\"`, `run: \"slurp\"`, `env: \"PATH\"`"), "{message}");
}

#[test]
fn permission_that_the_logic_names_is_right() {
    for (written, logic) in [
        ("run: \"date\"", "run(\"date\", {})\n"),
        ("run: \"date\"", "local PROGRAM = \"date\"\nstart(PROGRAM)\n"),
        ("run: \"date\"", "shell(\"date +%H\")\n"),
        ("run: \"date\"", "run('/usr/bin/date')\n"),
        ("run: \"node tools/usage.js\"", "run(\"node\", { \"tools/usage.js\" })\n"),
        ("services: \"audio.*\"", "sys.call(\"audio.volume\", 1)\n"),
        ("services: \"audio\", \"audio.volume\"", "sys.watch(\"audio\", f)\n"),
        ("services: \"say:*\"", "sys.call(\"say:bar\", {})\n"),
        ("services: \"sound\"", "sound.play(\"a\")\n"),
        ("services: \"files.write\"", "canvas.save(\"a.png\")\n"),
        ("env: \"PATH\"", "run(\"a\", {}, { env = { PATH = \"/bin\" } })\n"),
        ("hosts: \"cam.local\"", "local a = 1\n"),
    ] {
        assert_eq!(unused_in(&[("s.plm", &allowing(written)), ("s.luau", logic)]), None, "{written} with {logic}");
    }
}

#[test]
fn permission_that_a_scene_uses_is_right() {
    for scene in [
        "permissions { services: \"battery\" }\nservice battery { level: 1 }\n",
        "permissions { services: \"camera\" }\non open { camera.on = true }\n",
        "permissions { services: \"battery\" }\nimport \"part.plm\"\n",
    ] {
        let part = ("part.plm", "library part\nservice battery { level: 1 }\n");
        assert_eq!(unused_in(&[("s.plm", scene), part]), None, "{scene}");
    }
}

#[test]
fn permission_is_looked_for_in_the_modules_of_the_logic() {
    let scene = allowing("run: \"date\"");
    let asking = ("s.luau", "local a = require(\"part/a\")\n");
    assert_eq!(unused_in(&[("s.plm", &scene), asking, ("part/a.luau", "run(\"date\")\n")]), None);
    let apart = ("part/b.luau", "run(\"date\")\n");
    assert!(unused_in(&[("s.plm", &scene), asking, ("part/a.luau", "return 1\n"), apart]).is_some());
    // A module whose name is computed may be any of them.
    let computed = ("s.luau", "local a = require(\"part/\" .. name)\n");
    assert_eq!(unused_in(&[("s.plm", &scene), computed, apart]), None);
}

#[test]
fn permission_of_an_included_file_is_shared_with_the_scene() {
    let shared = allowing("run: \"date\"");
    let files = [("s.plm", "include \"shared.plm\"\n"), ("shared.plm", &shared), ("s.luau", "run(\"date\")\n")];
    assert_eq!(unused_in(&files), None);
}

#[test]
fn permissions_of_a_library_are_its_own() {
    let library = format!("library part\n{}", allowing("run: \"date\""));
    let files = [("s.plm", "import \"part.plm\"\n"), ("part.plm", &library), ("s.luau", "run(\"date\")\n")];
    assert_eq!(unused_in(&files).map(|(line, _)| line), Some(2));
}

#[test]
fn what_could_not_be_read_is_said() {
    let scene = allowing("run: \"date\"");
    let (_, message) = unused_in(&[("s.plm", &scene), ("s.luau", "\nrun(name)\n")]).unwrap();
    assert!(message.contains("`s.luau:2` computes a name"), "{message}");
    let scene = format!("import \"gone.plm\"\n{scene}");
    let (_, message) = unused_in(&[("s.plm", &scene), ("s.luau", "local a = 1\n")]).unwrap();
    assert!(message.contains("`gone.plm` could not be read"), "{message}");
    let scene = allowing("services: \"audio.volume\"");
    let (_, message) = unused_in(&[("s.plm", &scene), ("s.luau", "\nsys.locale()\n")]).unwrap();
    assert!(!message.contains("computes a name"), "{message}");
    let (_, message) = unused_in(&[("s.plm", &scene), ("s.luau", "\nsys.call(name)\n")]).unwrap();
    assert!(message.contains("computes a name"), "{message}");
}
