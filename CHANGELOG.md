# Changelog

All notable changes to this project are written here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the versions
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.4.1] - 2026-12-28

### Added

- `[[project.installed]]` in `config.toml` says where a folder lives once installed (`from = "widgets"`, `to = "shell"`).
  The imports, includes, mounts, modules and images of its files are then found from that place too, by the check and by
  `--structure`. The programs behind `scene-check`, `luau-types` and `shell-check` find them too: they are run on a
  temporary copy of the project where these folders are installed.

### Changed

- A template (`size: {{W}}, {{H}}`) was told "this `}` closes nothing", often far from the cause. The message now names
  the blank, where it is, and says to leave the file out with `[project] ignore`. It is still an error: the engine refuses
  such a file. A blank elsewhere than in a value (`when {{ON}} {`, `scene {{NAME}} {`), about which nothing was said, is
  told too.
- `--structure`, when a file is not found, also proposes to say where it is installed.

## [0.4.0] - 2026-12-27

### Security

- The rules written by a project are a program: they are built and run only after you agree to it, once per project, with
  the new `--trust`. Until then a check of such a project stops with exit code 2. A CI sets `LINT_TRUST=1`.
- `cargo` builds these rules from their own folder, and no longer follows the `.cargo/config.toml` of the folder where the
  lint is started.
- The programs that the git configuration of a project can name (`core.fsmonitor`, filters, hooks, the download of a
  partial clone) are not run any more. A file kept by git-lfs can then be seen as changed when only its date is, and a
  partial clone that lacks an old version of a file is checked whole.
- Agreeing to the rules of a project removes what was already built in its `.git`, and shows every file of their folder,
  those of a `.git` inside it included: a project could bring a binary, or a source file, that nobody was shown.
- What the lint writes (`--fix`, `--write-baseline`, its own files) goes through a temporary file that is always new. A
  link left by the project under the name of that file led the text outside the project; 0.3.0 does it too.
- git 2.31 or later is required, and an older one stops the run: it ignores the settings that keep the programs of a
  project from running.
- The control characters of a name or of a text read in a project are shown as `�`, as are those that turn the order of a
  text and most of those that show nothing: they could rewrite the terminal, or show a name as another.
  `--scope` still gives the exact names.

### Added

- `written-secret` knows the keys of OpenAI (`sk-proj-`), Google (`AIza`) and Stripe (`sk_live_`), the temporary keys of
  AWS (`ASIA`) and the user tokens of Slack (`xoxp-`).
- New rule `missing-permission`: a program, a service, another scene, a machine or a variable that the logic uses and that
  the `permissions` of its scene do not allow. The scene compiles, then the engine refuses the call. It also asks about
  what is allowed too widely, such as `run: "sh"`. It acts only once `config.toml` names it.
- New rule `refused-argument`: what a function of the engine is given and refuses while the scene runs. A file outside its
  folder, a loudspeaker opened as a microphone, two commands in one `say`, an address instead of a file, a function sent
  with an event. It also asks about an event sent without all that its declaration carries, which the engine never says.
  It acts only once `config.toml` names it.
- New rule `unknown-name`: a key that no keyboard gives, such as `on key Page_Up` (the engine says `Prior`), `on key Space`
  or `held("A")`, for which nothing ever happens. It also asks about a zone, a field, a service, an action or an option
  that nothing has, with the closest name. It acts only once `config.toml` names it.
- New rule `missing-keyboard`: it asks about the keys that a scene waits for while none of its surfaces asks for the
  keyboard. It acts only once `config.toml` names it.
- New rule `accessible-control`: it asks about the zones and the fields that a screen reader cannot name, the toggles and
  the tabs whose state is never told, and the sliders that it cannot turn. It acts only once `config.toml` names it.
- New rule `idle-property`: a property that the engine reads and never uses where it is written, such as `tight: true` on
  a text without a `width:`, `blend` outside a `body` or `anchor` on a window. It acts only once `config.toml` names it.
- New rule `unguarded-control`, which only asks: a password shown as it is typed, a screen that locks and never opens
  again, an answer to polkit, a deletion of everything or a payment that an agent could give in place of a person, an
  answer to a pairing that does not name its question. It acts only once `config.toml` names it.
- New rule `scene-check`: what `pleamar --check` says of each scene, in the file and on the line that it names. Its notes
  are questions. Nothing is kept between two runs. It acts only once `config.toml` names it.
- `ToolRule` has three new methods, each with a default: `runs_on`, `keeps_outputs` and `interpret_among`.
- `unsafe-script` asks about what is typed in a secret field and given to a program as an argument, which any program of
  the machine can read.
- `file-dependency` asks about a Luau file that nothing loads (the engine only starts the logic that bears the name of its
  scene, and what it requires) and about an image whose file is not there: the engine says nothing of either.
- `redrawn-shape` has an option, `ask_unsure` (default `true`): `false` leaves out the questions that rest on numbers
  alone, a component whose corner is unknown or measures equal without a common `let`. Nothing changes without it.
- `--structure` gives the kinds of rules that `config.toml` does not name, and that check nothing (`unnamed_kinds` in
  JSON).

### Changed

- A change of `config.toml` no longer makes every file be judged again: only those of the rules whose settings changed,
  and a comment costs nothing. The first run after the update judges everything once.
- Past 10 000 remembered results, those not used for the longest time are forgotten, instead of all.
- A program that fails on some files no longer hides what it says of the others: the run gives them, and ends with exit
  code 2.
- A run reads its own program, and that of the rules of a project, only when they changed.
- When the rules of a project are built, the build folders of crates that are gone are removed from the cache.

### Fixed

- `luau-types` makes the definitions of a scene again when a file that it includes changes, even one that git ignores, and
  `LINT_CACHE=0` no longer takes those kept. For a scene that joins an installed library (`lib:`) or a file outside the
  project, they are made again at each run.
- `file-dependency` no longer finds a circle through a `require` that waits for the call of a function.
- `unsent-event` knows the events of a live document: `on("html:app", …)` is no longer asked about when the scene
  declares `image app = html from page live`. A name that no such image has is still asked about, with the closest one.
- `luau-types` knows `html.post`, `html.theme`, `html.restart` and the row of an event, `emit("tell", data, row)`, which
  `pleamar --luau-types` does not declare.
- When `pleamar --luau-types` or `luau-compile` fails, its first line that says something is told, and for the first the
  signal that stopped it, if any.

## [0.3.0] - 2026-12-26

This version checks how a project is built, not only how its lines are written:

- `--structure` draws the map of the scenes, components and folders, gives a verdict on the foundation, and proposes one
  step at a time, with what it would change;
- the order of the folders, once approved, is written in `config.toml`, and a call against it is a fault;
- what cannot be read in a file is told with its line, what is wrong and what to write;
- new rules look for unsafe scripts, written secrets, and shapes or animations written again instead of called.

**To know before updating**: the default output groups alike findings (`--each` gives one line per finding), and `syntax`
is always on, so a badly written scene is a `critical` fault.

### Changed

- `vendor/install.sh` installs `luau-compile` 0.751 (0.749 before).
- Almost every message says what to do, after what is wrong (`trailing space: remove it`). A baseline does not change:
  it notes the text of the line, not the message.
- What cannot be read in a file is told by `syntax`, once, and no longer by `function-length`, `nesting-depth` and
  `suspicious-code`. `syntax` is a reserved rule name.
- `comment-language` asks only when a word hints at another language, whatever the length of the comment: the lack of a
  common English word alone, usual in titles and lists, is no longer a doubt.
- `suspicious-code` no longer asks about the usual test of "not a number": `v ~= v`, or `v == v` beside an `and`.
- `redrawn-shape` asks whether one component should draw the shape that several components of one size each draw.
- The line `other varying parts not shown: --each` is written before the summary, not after it.
- `--structure`, step 5: a new `pages/` folder is written like the other folders of the project, not like its files.
- `--structure` keeps its answer under git's folder and gives it back at once while nothing that can change it has
  changed. `LINT_CACHE=0` turns it off.
- Results with faults are remembered like the others, and so are those of `file-dependency` and `unused-permission`,
  which are used again only while each file they asked about is still there, or still absent. A run where nothing changed
  is faster; its output is the same.
- A run reads each file once and cuts it once, whatever the number of rules; `layer-call`, `redrawn-shape` and
  `redrawn-motion` share one map when they judge the same files. No output changes.
- `--structure` judges the scenes and the components side by side, and `--all` no longer holds every rule comparing
  several files until the definitions of the scenes are made; the longest files go first to ShellCheck and `luau-lsp`.
  No output changes, whatever the number of cores.
- `function-length`, `nesting-depth` and `luau-global` read Luau with the `full_moon` library (MPL-2.0), a new
  dependency. On a file that the library cannot read whole, the first two measure nothing. `luau-global`
  says nothing any more of a `name =` inside an interpolated string on several lines, nor of `_G` in a `#!` line.
- `body-shape-property` and `literal-outside-let` read the scene as the engine does, not line by line.
  `literal-outside-let` now judges what follows a `let` on its line (`let a = 1; box { width: 12 }`) and leaves a
  `let` written over several lines in parentheses whole.
- `--structure` gives a verdict on the foundation of the project (`to rebuild`, `to improve`, `sound` or `to check`),
  with the facts and the practice behind each fault; when it is to rebuild, it proposes what to aim at and the first
  step only. Its JSON has a new `foundation` field.
- `--structure` tells, after the layers, the folders whose names are not written alike and those whose pieces do not
  match their place; its JSON has a new `folders` field.
- The `reference:` line of each step of `--structure` names the practices the step is about, with their sources, taken
  from one catalogue ([docs/practices.md](https://github.com/morganorix/pleamar-lint/blob/v0.3.0/docs/practices.md)).
- The default output changes: a finding written twice is written once, and three alike findings or more of one
  rule may make one group (a first line, then the line numbers of each file). `--each` gives back one line per
  finding, repeats included. Doubts are sorted by level, then file and line.
- `--format github`: one annotation per group, faults by level then doubts; a message over 4096 characters says how
  many places it leaves out. The summary line announces repeats as the text output does.
- `--format json`: a finding of a group has a `group` number. `format_version` stays `1`.
- `--structure`, step 3: a component is proposed to be called only when it writes the sequence and nothing else (`let`,
  `size`, `gap`, `align`, `padding` and a `row`, `column` or `group` around do not count), and when each argument of
  each place and of its body is taken from one of its parameters or written alike everywhere. A component that takes
  something that varies from a parameter but has values of its own is not proposed: its writing counts as a place, and
  a note names them (`writes only this sequence, with its own values for`). The body of an original no longer makes a
  part of its sequence be told again, even when the sequence has too few places outside that body to be told. A
  parameter read in a text (`"{title}"`) counts as read. JSON gains `near`, the `name` and `own_values` of that
  component or `null`, for each sequence of `later.assemblies`.
- `--structure`, step 3: one sequence for one group of lines (the other cuts are folded into it and named); a sequence
  shared by two scenes is told once; the folded cuts are counted and named in one line; sequences of components that
  only draw strokes are counted and not told; `pleamar-lint: allow repeated-sequence -- <reason>` leaves one.
  `repeated-sequence` is a reserved rule name. JSON gains `folded` in each sequence (those of `left_on_purpose` too),
  and `strokes_only`, `left_on_purpose` and `unused_markers` in `later.assemblies`.
- `--structure`, step 4: the long files are looked at in order up to the first with a block to cut; a cut library is
  not told the surnames of the scene.
- `--structure`: values `to check` are named first (`values`, also in `later.to_check_first`); an animation that reads
  a state says it is not compared further; the note on surnamed imports of step 4 also covers an alias written by the
  scene of a part; pages with nothing to cut give way to finishing.
- `--structure`: drawings `to check` are named (`generic components`, also in `later.to_check_first`). Steps 3 to 5:
  what an animation does not compare is said so; mixed gestures name their scenes and entries; a stage with nothing
  to propose gives way to the next one and keeps its `left as it is` lines; `import` lines are spoken of only when one
  is given; no component is written in a test, example, prototype or generated file; steps 3 and 5 end also on what is
  left with its reason noted; step 4 says how a surnamed import is read in the part.
- `--structure`, steps 3 to 5: a component that already writes a sequence is called from its own file; no destination
  is in a test, generated or other group's folder; a new library says which `import` lines it needs; step 4 gives the
  `include` line and never moves a block that holds other pages, and a `surface` drawn by its pages alone is not a
  page; step 5 tells what the drawings vary; a stage `to check` is named instead of a bare `nothing to propose`; quiet
  scenes are counted in one line. JSON gains `later.to_check_first`, `later.step.left`, and `writes` and `original`
  for each entry; `later.assemblies.sequences` holds each sequence once.
- `--structure`: scenes that share no file are never linked. No step proposes an import between two such groups: a value
  repeated in several of them has one destination for each, libraries stay in the folder of their group, and one line
  says that sharing them is a choice of the project. JSON gains `instruction.apart`, and a value may have several
  entries, one for each group. A scene set aside that reads two groups receives each proposed name once, a question
  that two groups share is asked once, and a single group at the root of the project no longer gets a
  `components/` folder for a single library.
- `--structure`: when a `let` moves to a file and a scene set aside would get another `let` of the same name too (one
  that another group moves or already has in a library, or one of the scene itself with another value), the
  instruction asks about it and proposes another name for the one that moves. JSON gains `instruction.same_names`, only
  in that case, with `moved_from` `null` for a `let` already in place.

### Added

- `syntax`, always on: a scene badly written is a `critical` fault, a `.luau` file badly written is a question, each with
  its line, its column, what is wrong and what to write ([rules](https://github.com/morganorix/pleamar-lint/blob/v0.3.0/docs/rules.md#syntax)).
- `layer-call`, option `orders`: the order of the folders, written and approved. A call to a higher or the same rank is
  then a fault, whatever the counts, also between folders of `.luau` files; `planned` names the stages to be made
  ([rules](https://github.com/morganorix/pleamar-lint/blob/v0.3.0/docs/rules.md#a-written-order)). Without this option nothing changes.
- `layer-call` tells the ways out of a call up, one `option:` line each (`options` in JSON): move what is called down,
  call it higher, or the exception to write; one that cannot be is not told. `redrawn-shape` and `redrawn-motion` tell
  their exception, and to move the component down first when it is above
  ([rules](https://github.com/morganorix/pleamar-lint/blob/v0.3.0/docs/rules.md#the-ways-out-of-a-call-up)).
- `layer-call`, option `max_exceptions` (3): from that many exceptions between two stages, `--all` and `--structure` ask
  once whether the written order is still the right one.
- `--structure` proposes the order to write, ready to be copied, and tells what the calls do against a written one
  (`proposed` and `written` in JSON) ([structure](https://github.com/morganorix/pleamar-lint/blob/v0.3.0/docs/structure.md#layers)).
- Rules of security, in the starting configuration: `injected-command` (a value from outside in the script of an
  interpreter), `written-secret` (a known key, or a text given to a name that says a secret; never repeated in any
  output), `unsafe-script` (a download run as it comes, any certificate accepted, a file that everyone may write) and
  `unused-permission` (questions only) ([rules](https://github.com/morganorix/pleamar-lint/blob/v0.3.0/docs/rules.md#injected-command)).
- Rule `file-dependency`: a `require` that finds no file, Luau files that require each other in a circle, an `import`
  that serves no scene; folders that depend on each other are a doubt ([rules](https://github.com/morganorix/pleamar-lint/blob/v0.3.0/docs/rules.md#file-dependency)).
- Rules `redrawn-shape` (a shape of the size and corner that a component declares to be, written again; an
  ellipse counts, an image does not, and a fault needs a `let` that both sizes are written with) and
  `redrawn-motion` (one animation written twice or more in a scene, the members of one group counting as one), in
  the starting configuration with `report = true` ([rules](https://github.com/morganorix/pleamar-lint/blob/v0.3.0/docs/rules.md#redrawn-shape)).
- Rule `layer-call`: a call that goes up the folders, against the order that most calls follow (never declared), in
  the starting configuration with `report = true`; `--structure` tells that order, the shared pairs and the circles
  (`layers` in JSON) ([rules](https://github.com/morganorix/pleamar-lint/blob/v0.3.0/docs/rules.md#layer-call)).
- A stretched ellipse (`scale:` other than 1) is no longer taken for a round one by `redrawn-shape`; `redrawn-motion`
  says it in full when two same animations are on one line.
- `--structure` judges the last three stages instead of saying that they come later: sequences of calls assembled the
  same way three times or more, long files (over 1000 lines of code) holding several pages or surfaces, and the copied
  animations and drawings left. The first stage with something to do gives its step. JSON gains `later`. Information
  only: exit codes, `--all` and `config.toml` do not change.
- `--structure` judges the `config.toml` too, as information only: ignored files that a scene reaches are counted and turn
  the answers that depend on them into `to check`; rules that are off, read nothing or exclude all their files, faults in
  the baseline, limits beyond twice the default, repeated allowed values and named files that are not there are told
  with their line. A comment keeps a remark only counted. JSON gains `configuration` and, in each scene, `ignored`.
  Also told: `ignore` taking away every file a rule reads, an absent extension that `--init` does not write, `exclude`
  taking 9 files in 10 or more, noted faults of a rule that is gone (no line: `null` in JSON), ignored files reached by
  a scene set aside only, and ignored folders or files that cannot be read.
- `--structure`, step 2: a component moved into a library of a generic folder says what was ranked before it; an
  entry is told only the states read at its own places; a place already told in part is written once. JSON gains
  `unreached`, the libraries of a folder that the scene does not import.
- `--structure`, step 2: a component that could only be moved is cited beside the one to call; the folders passed over
  are told whatever the destination; a scene set aside that calls a moved component is given its `import`; a layer
  piled on a told one says so; a name declared otherwise than by a `let` in the library is a collision; names declared
  by `pages`, `windows`, `hints` and `mount … as`, and local `let`s, are followed; values of piled layers are joined
  by ` and `. JSON gains `piled` and the refusal `movable`.
- `--structure`, step 2: the library proposed for a new component is one that sees the names of its fixed values
  when its folder has one; else each name it does not see is told, with its declaration and what to do. Each layer
  needs its own value, a name that is already another `let` there is said, and so is why a library was preferred.
- `--structure`: the map of a project, its components, parts and scene roots, who calls them and which are generic
  (docs/structure.md).
- `--structure` tells whether the common values of a project (colours, durations, text sizes) have names, for each
  scene and for the project, and gives the first step to take; `--format json` gives the same.
- `--structure` tells apart a local `let` or `spring` that takes the name of a common one: a duplicate to delete, or an
  override that is kept. Proposed names are told provisional; a scene to check no longer blocks the others.
- The first step of `--structure` gives the places of a value one line for each file, the commands that film the scenes,
  the files left aside and when to run it again; the answers are explained under the summary. A literal inside a
  calculated `let` is counted. The name attached to a value is one that all its places see, and no `import` of a circle
  is proposed, the theme included. The question about a value written for several properties is gone.
- The name of a value is ranked in one way in the judgement and in the first step. The step tells the text check
  before the images, checks every scene that reaches a file it changes, says once when a step and when the work are
  done, speaks of `move` only when a value moves, and accepts a shared scale for text sizes.
- `--structure` counts the `width:` and `span:` of an arc and a filled `row` or `column` among the drawings, keeps the
  values that an animation reads, and counts a drawing that several generic components carry.
- `--structure` tells which drawings and animations are written three times or more, and whether generic components
  exist for them, for each scene and for the project; `--format json` adds `components`.
- `--structure` gives a second step once the values need none: make a component of each copied drawing, with its
  destination, its parameters, the rules of the language, the questions and the checks; `--format json` adds
  `component_instruction`.

### Fixed

- In the map, a state declared by another library that the scene imports, and that the component's file does not
  import itself, counts as state used by a component.

- In a copied animation, a `let` is no longer erased: what it holds is compared. The answer no longer depends on
  which name was looked up first.
- The `%` of a percentage ending a line no longer joins the next line to it.
- The line after an event of the logic (`event NAME ->`) is read on its own: it was taken as its continuation.
- Thousands of `mix(`, `if(` or `pick(` written in one another no longer fill the memory, and a name of the logic with
  thousands of parts no longer stops the program.
- `undeclared-write` and `unsent-event` judge the names that start like a parameter of a `mount` or like a field of a
  `service`: only the name after `as`, or that of the service, belongs to the engine.

## [0.2.0] - 2026-12-24

### Changed

- **Breaking, for the rules of a project**: `Rule` is now `Send + Sync`. A rule that keeps an `Rc`, a `Cell` or a
  `RefCell` must use an `Arc`, an atomic, a `OnceLock` or a `Mutex`; the others build unchanged
  ([project-rules.md](https://github.com/morganorix/pleamar-lint/blob/v0.2.0/docs/project-rules.md#several-rules-at-once)).
- The rules run at the same time, on as many threads as the machine allows, those of one real core left free: over
  twice as fast on four cores without `shell-check`, whose external program takes most of the time of a run that has it.
  `shell-check` and `luau-types` keep to the same limit: they no longer take the whole machine.
- `unused-name` and the other rules that read the names of the Luau files: these files are read faster.

## [0.1.1] - 2026-12-23

### Changed

- `unused-name`: when a file of the project is not given to the rule, one doubt per missing file, on the line that
  cites it, instead of one doubt per name.

### Fixed

- `unused-name`: a name made by a `repeat` is shown with its `$` in the doubt about a library that nothing imports.

## [0.1.0] - 2026-12-23

First version: a linter for [pleamar](https://github.com/k4ditano/pleamar) projects, used as a
[Claude Code](https://claude.com/claude-code) skill or on its own.

### Added

- Checks of scenes (`.plm`), logic (`.luau`) and shell scripts, one line per fault, by default only on what changed
  since `main`.
- Types of the Luau against the names of the scene (luau-lsp) and shell scripts (ShellCheck).
- Likely mistakes, copied code, function length and nesting, comments, names, and the conventions of a project,
  written in its configuration or as small Rust rules.
- A starting configuration (`--init`), accepted faults (`--write-baseline`) and exceptions with a reason.
- Correction of what can be proven (`--fix`) and renaming from a map (`--rename`).
- Proofs that only names, only comments, or nothing the Luau does changed (`--same-names`, `--same-code`,
  `--same-logic`).
- Output as text, JSON or GitHub Actions annotations (`--format`).
- Programs for Linux x86_64 and aarch64, and `vendor/install.sh` for the tools the checks run.
