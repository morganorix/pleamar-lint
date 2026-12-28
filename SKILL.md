---
name: pleamar-lint
description: Lint a pleamar project (.plm, .luau, shell scripts), with one line per fault. Use it after editing such a project, before declaring the work done, and to set the lint up on a new project.
---

# pleamar-lint

## First use

No `target/release/pleamar-lint` in the skill folder, or no `.pleamar-lint/config.toml` in the project: follow
`docs/start.md` (build, starting configuration, first run).

## Run

```sh
<skill folder>/target/release/pleamar-lint [--config FILE] [--all] [--scope] [--write-baseline] [--each] [--format text|json|github] [ROOT]
<skill folder>/target/release/pleamar-lint --init [ROOT]      # writes a starting configuration, once
<skill folder>/target/release/pleamar-lint --help | --version
```

`ROOT` is the project folder (default: current folder).
Unchanged project: under a second. A changed `.plm` takes a few more when `luau-types` is on: `pleamar` compiles the scene.

## Map

`--structure [ROOT]` answers whether the common values of a project have names, tells the drawings and animations
written several times, gives one step to take (names for the values first, then a component for each copied
drawing, then assembled pieces, pages and finishing), then shows its pieces and who calls them; it checks and writes
nothing. `--format json` for a program.
It also judges the `config.toml` (ignored files a scene reaches, rules that hide or freeze), as information only:
never edit the file on its word alone. Details: `docs/structure.md`.

To follow the step it gives:

- ask before changing a project that nobody asked you to change;
- do the gestures in the order given, one step only, then run its checks;
- where it asks a question, take the default unless you know better, and say which you chose;
- a proposed name is provisional: read the cited places and name the value after the role they share;
- for a copied drawing you leave (another role, pieces of an icon), note why, and do not redo it on a later run;
- delete only the duplicates it lists; a local override is meant, keep it;
- never edit a file marked as generated; if the step cannot be followed as written, say so instead of adapting it
  silently.

## Fix

`--fix [FILE...]` corrects end spaces, useless `allow` comments and Luau statements sharing a line, each file proven
unchanged in behaviour before it is written, then checks. `--fix --dry-run` shows the diff and writes nothing. Run it
before fixing these faults by hand. Details: `docs/fix.md`.

## Rename and prove

Steps and details: `docs/rename.md`.

- `--rename MAP [--dry-run]`: replace whole names as `MAP` says (`old new [glob]`); all or nothing.
- `--same-names BASE[..AFTER]`: prove that only names changed.
- `--same-logic BASE[..AFTER]`: prove that the Luau compiles to the same instructions.
- `--same-code BASE[..AFTER]`: prove that only comments changed.
- `[project] ignore = [".notes"]` in `config.toml`: never read by the check, `--rename` or the proofs. For a template too
  (`size: {{W}}`).
- `[[project.installed]]` with `from = "widgets"` and `to = "shell"`: these files write their paths for the place they are
  copied to at installation.

## Scope

By default only the files changed since `main` and their dependents (by name) are checked.

- `LINT_BASE=<git reference>`: count the changes from it instead of `main`.
- `LINT_ADD="f1 f2"`: add files the names do not reach.
- `LINT=all` (or `--all`): check everything.
- `LINT_CACHE=0`: do not use the remembered results (doubts included).
- `LINT_FAILURES=1`: run only the rules that failed last time.
- "you did not agree to run it yet": the project has rules of its own, which are a program. Never set `LINT_TRUST=1` nor
  write the agreement yourself: ask the user to read them and to type `pleamar-lint --trust [ROOT]`.

A line `scope: ...` says what was checked. Details: `docs/scope.md`.

## Read the output

- All green: one line, `pleamar-lint: ok (N files, M rules; scope: ...)`, exit code 0.
- Findings: `file:line: rule: message` (path from the root), under one title per level
  (`critical:`, `high:`, `medium:`, `low:`, the most serious first), sorted by file then line, then
  `pleamar-lint: N findings (2 critical, 1 low; M rules)`; exit code 1 whatever the level. Fix each one, run again.
- Groups: alike findings of one rule may be one line ending with `(N findings, M files)`, then the line numbers of
  each file. Fix every line listed; `--each` writes one line per finding.
- Doubts: `to verify (level): file:line: rule: message`, after the findings; the last line counts them and the exit
  code does not change. Do not ignore one: check it in the code, then fix it, or justify it with `allow` (below).
- Usage or configuration error: one line `pleamar-lint: error: ...`, exit code 2.

## Allow one finding

Only when the code is right and the rule is wrong for this line: a comment on that line or the line above,
with a reason.

```
grid { columns: 8 }   // pleamar-lint: allow literal-outside-let -- the language wants a literal
```

Comments: `//` in `.plm`, `--` in `.luau`, `#` in `.sh`. A marker without a reason, or naming an unknown rule,
is itself a finding (`exception`); so is a marker that silences no fault.

`syntax` says where a file is badly written, always on: correct it first, the other rules judged that file in part.

`allow repeated-sequence -- <reason>` leaves a sequence of calls that `--structure` tells, on the first line of one of
its places. No check says it useless; `--structure` does.

## Note faults already there

`pleamar-lint --write-baseline` writes `.pleamar-lint/baseline.toml` from the whole project: the faults it lists stay
quiet, a new one is reported, an entry that no longer matches a fault is reported as `stale`. The last line gives
how many faults the baseline keeps quiet. Details: `docs/baseline.md`.

## Configuration

`<project>/.pleamar-lint/config.toml`: which rules run and on which files. A rule absent from it does not run;
an unknown key is an error. Generic kinds (`forbidden-pattern`, `declared-names`, `duplicate`, `header-comment`,
`same-value`) give as many named rules as the project declares, each with its own message. Two more kinds judge
quality: `similar-code` (blocks copied, names changed) and `comment-language` (a comment not in English).
`redrawn-shape` and `redrawn-motion` report a shape or an animation written again beside its component.
`layer-call` reports a call that goes up the folders, against the order written in its option `orders`, else the one deduced
from the calls. `--structure` proposes the order to write: show it to the user, who approves it, before copying it.
`file-dependency` reports a `require` that finds no file, files or folders in a circle, and an import that serves
no scene. It asks about a Luau file that nothing loads and an image whose file is not there.
Security: `injected-command` (a value from outside in the script of an interpreter), `written-secret`, `unsafe-script` and
`unused-permission` (questions only). `missing-permission` finds what the engine will refuse: add the permission it names
only when the call is wanted. `refused-argument` finds a value that the engine refuses whatever the permissions: change the
value. `unknown-name` finds a key that no keyboard gives (write the name it proposes) and asks about a zone, a field or an
action that nothing has. `missing-keyboard` asks about keys that no surface asks for:
add `keyboard:` to one. `accessible-control` asks about what a screen reader cannot name: add the `label:`, or the state
that it asks for. `idle-property` finds a property that does nothing where it is written: remove it, or add what it names.
`unguarded-control` asks about a precaution left out: a password shown, a lock without a way back, an answer that an
agent could give in place of a person. `runners` names the functions of the project that start a program. A secret that was
found is to be revoked, not only removed; never copy it in an answer.
Three kinds run an external tool: `shell-check` (ShellCheck), `luau-types` (luau-lsp, with the `pleamar`
definitions; `PLEAMAR` names the program, else `PATH`) and `scene-check` (`pleamar --check` on each scene). Install the tools once with `vendor/install.sh`;
without them the rule fails with a line that says so (exit code 2). Rules of the project
itself: a small Rust crate in `<project>/.pleamar-lint/rules/`, built when it changes (`docs/project-rules.md`).

## More

The practices behind the rules and the steps, with their sources: `docs/practices.md`.

- `docs/start.md`: first use on a machine and on a project.
- `docs/fix.md`: `--fix`, what it corrects and what it never does.
- `docs/output.md`: `--format json` and `--format github`.
- `docs/config.md`: configuration format.
- `docs/scope.md`: targeted scope, cache, `--scope`.
- `docs/baseline.md`: baseline of known faults, `--write-baseline`.
- `docs/naming.md`: naming rules in report mode, and `--plan` (plan of renames, Markdown, changes no file).
- `docs/review.md`: what a lint cannot judge (split, responsibility of a file, direction of dependencies, a useful
  comment): questions Claude asks about what changed, on request.
- `docs/rules.md`: every rule, its options, faulty and correct examples.
