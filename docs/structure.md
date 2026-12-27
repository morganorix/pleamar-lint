# The map of a project: `--structure`

```sh
pleamar-lint --structure [ROOT] [--format json]
```

It tells whether the common values of a project (colours, durations, text sizes) have names, tells which drawings and
animations are written several times, which pieces are assembled the same way several times and which files hold
several pages, says whether the project stands on a [good foundation](#the-foundation), gives one step to take (the
values first, then the components, then the last three), then shows which
pieces the project has, who calls them and which are generic. It is not a
check: it adds no rule and writes nothing in the project. Exit code 0 whatever the answers, 2 for a wrong command
line or a file that cannot be read.

In a git repository the answer is kept under `$(git rev-parse --git-dir)/pleamar-lint/structure/`, one for each form
(text, JSON), and given back while nothing that can change it has changed: the program, the listed files and the
content of those read, the configuration and its path, what cannot be read, the baseline. A date alone changes
nothing. `LINT_CACHE=0` neither reads nor writes it, a run in error is not kept, and past 50 answers those
not used for the longest time are forgotten, down to 40. Without a repository nothing is kept.

It needs no `config.toml`. When there is one, `[project] ignore` is respected, and the file itself is judged ([The configuration](#the-configuration)). `--structure` goes with no other
action, nor with `--all`, `--scope`, `--fix`, `--write-baseline` or `--format github`.

The output is, in this order: the summary, the verdict on [the foundation](#the-foundation), the answers about the
values, the step to take or `nothing to propose`,
the drawings and animations written several times, what is said of the [configuration](#the-configuration),
[the last three stages](#the-last-three-stages-assembled-pieces-pages-finishing), then the map.

## Tests, examples and prototypes

A file is set aside when one of its folders is named `test`, `tests`, `example`, `examples`, `prototype` or
`prototypes`, or ends with `-example`, `-examples`, `-test`, `-tests` or `-prototype`, or when `prototype` is in its
name, whatever the case. Its scenes are judged and shown after the
others, labelled, and do not change the answers of the project. When a project has no other scene, they are its main
scenes.

## Common values

A **common value** is a colour, a duration or a text size written three times or more in the files one scene reaches,
outside `spring` and outside a `let` whose whole value is one literal (that one is the name of the value). A literal
inside a calculated `let` (`let faint = mix(#8b8f95, ink, t)`) is counted like any other; a bare number there is no
text size. Two ways of writing one colour (`#FFF`, `#ffffff`) are one value; two opacities are two.
A text size is the `size:` of a `text` or an `input`.

**Never counted** (they are no choice of design): `0ms` (no time), a fully transparent colour, a text size of 0.

A value is proposed only where the language takes a name, tried with `pleamar --check`: a colour in `color`,
`colors`, `fill`, `border`, `shadow`, `gradient`, `selection`, `outline`, `glow`, `caret`, a component call or a
parameter default; a text size; a duration **in a calculation** (`t > 200ms`, `min(1, t / 200ms)`). After `~`,
`after`, `for`, `every`, `hold`, `wait`, `keep` or in a range, the language takes only a written duration: those
repeated are told in one line, with their counts and no places, and change no answer.

## Which names a file sees

One rule answers for the name attached to a value, the duplicates and the destinations. An `import … as Name` gives
other names and is not counted. The list of the names of the project, which decides between `bypassed` and `absent`
(and is told as a count), is another thing: an inventory of every name the files of a scene declare, whoever sees each
one.

- **A scene and its parts**: their own names, then what they import.
- **A library**, `strict` or not: its own names and what it imports. What the step proposes never counts on the names
  of the scene that uses it.
- **A file brought by `mount`**: its own names and its imports (and its parameters), never those of the scene.

The name attached to a value (`named` in JSON) is one that every place of it sees: a name of a file loaded by
`mount` or imported with `as` is not attached to a place that does not see it. The names of a value are ranked in one
way, for `named` and for the step alike: seen by every place, then of a library, then declared in the file of a place,
then by file and line. When the step finds no name that every place sees, it gives the `import` that makes one visible.
When that import would close a circle, the name moves to another destination instead: the other
libraries that name such values, then the theme, each only if it closes no circle, else a new file that imports
nothing.

## Names and local overrides

A common value is a default that what uses it may replace, in its own file. A `let` or `spring` of a scene (its parts
included) or of a component, with the name and the kind of one declared by a library that its file sees, is:

- **a duplicate** when both are the same written value: the step asks to delete it (`file:line` of both), even if no
  value is repeated three times. In a file that several scenes read, only when every one of them sees the common name;
- **an override** when the value differs: listed apart (`local overrides, kept`), never deleted, never counted as a
  repetition or as a name being ignored. Two computed values written alike are neither.

A parameter whose default is the common value (`component Tile(ink: color = INK)`) is neither a duplicate nor an
override.

A file whose first ten lines hold a comment saying `generated` or `do not edit` is never edited: its values are not
proposed. The names it declares exist.

## Answers

The words are explained in the output, under the summary.

| Answer | When |
|---|---|
| not needed | nothing repeated and nothing named |
| present | named, nothing repeated |
| bypassed | names of that sort exist and code repeats values all the same: complete, create nothing for them |
| absent | values are repeated and nothing names any |
| to check | an import is not found (where the answer would be absent or not needed), or generated files hide a repetition |

Each sort has its answer, for each scene and for the project (its main scenes). A scene `to check` for a sort is left
out of the project's answer for that sort, and told apart with what it lacks; a sort is `to check` for the project only
when no main scene can judge it. A scene `to check` for some sorts only is told so, with those sorts: its other sorts
are judged. The answer of the project is the gravest of the sorts, in the order of the table,
`to check` only when all three are.

## The first step

Given when a sort of the project is `bypassed` or `absent`, or when there is a duplicate to delete: at most ten values,
the most repeated first, with the places of each grouped by file, one line for each file (`card.plm:335,336×2`), the
name they have or a
provisional one, the files to create or complete and who imports them, the gestures in order, the rules of the
language that matter, the questions of meaning each with its default answer, and the checks.

- **Destination.** A value stays in its scene when that scene alone reads it, and in its library when only one library
  writes it. A library is created or completed when two scenes, a shared component or several files read it: one that
  already names such values, first one that the reading scenes already import, then the one that names the most; else
  `theme.plm`, created beside the library of another sort when there is one.
- **Scenes that share no file.** Scenes that share a file, directly or through others, are one group. No step
  proposes an import between two groups: a module that is installed or copied alone keeps working. A value repeated in
  several groups counts once among the ten and has one destination for each group: the scene if it alone reads it,
  else a library of the group, inside the folder that all the files of the group are in. An existing library is only
  completed for the group that reaches it already; two groups that would create the same file get `theme.plm` and
  `theme_2.plm`. A scene set aside that reads two groups receives each proposed name once: the second group gets another
  one. One line says that sharing the value between them is a choice of the project (scenes always shipped together),
  with its default answer: keep them apart. In JSON, the value has one entry for each group, one after the
  other, and `instruction.apart` lists those values. When a `let` moves to a file and a scene set aside
  would get another `let` of the same name too (one that another group moves, or has already in a library; or one of the
  scene itself with another value), the name of the project is not changed: a question names the files and the scene, and
  proposes another name for the one that moves (the second when both move). In JSON, `instruction.same_names`, only
  when there are some; `moved_from` is `null` for a `let` already in place.
- **A sort does not scatter.** Once a value of a sort goes to a library for a scene, the other values of that sort that
  the scene reads go there too. This is decided over all the values, before the list is cut to ten.
- **Names are provisional.** `tint_ff0000` or `text_size_11_5` repeat the value: the linter does not know the role.
  The step asks to name each after the role its places share, in the form of the project's names (three are cited, as
  examples: the chosen name is first searched in the whole project). One name for each role; for a text size that
  serves many close roles, a shared scale (`font.body`, `font.caption`) is accepted.
- **What moves and what is replaced.** At each place only the written value is replaced by the name, even inside a
  calculation, which stays where it is. Only a `let` whose whole value is one literal may be moved, when its value line
  says `move`; the step speaks of it only then.
- **Left aside.** A test, example or prototype file that writes a cited value too is told in one line with its count of
  places: it does not count and no step changes it.
- **Text first.** The surest check: each value put back where its name stands gives the original text again, apart from
  the `let` lines added or deleted, the added `import` lines and the spelling (`#fff`, `#ffffff`).
- **Images.** They complete it. An image that shows the time or live data may differ without a fault: both versions are
  then filmed at the same time. The step gives one `pleamar --scene X.plm --film <folder> --seconds 2` for each scene
  that reads a value. The logic of a filmed scene really runs, and a scene at rest shows neither its pages nor its
  menus: they are opened with
  `--mouse` (`emit:`), or what was not seen is noted.
- **Again.** A step is done when the checks pass and the values it cites are no longer told. `--structure` run again
  gives a new step 1 with the next values; the work is done when no value is told any more.
- **Duplicates alone.** When no value is to be named, the goal, the steps and the end criterion speak of the
  duplicates.
- **Scenes to check.** Each scene that reads a value of the step, and each one, set aside or not, that imports or
  includes a file the step changes, has its `pleamar --check` line (a name added to a library may clash there). A file
  of the step that a scene to check reads too is said so.

The `reference:` line of a step names the practices it is about, with their sources
([practices.md](practices.md)). It says what the step is about: neither the linter nor a project that follows it is
certified or conform.

## Drawings and animations

A second judgement: what is drawn or animated several times, and whether **generic components** exist for it. Its
step is [the second one](#the-second-step-components). The thresholds below are fixed; none depends on a project.

- **Shape.** A drawn element with a `size:` or a `radius:`: `arc`, `box`, `ellipse`, `figure`, `image`, `path`,
  `shader`, and a `row` or a `column` that has both a `size:` and a `fill:`
  ([language reference, §8](https://github.com/k4ditano/pleamar/blob/main/docs/11-language-reference.md)).
  Its measures are its kind, its dimensions and its `corner`, and for an `arc` its `width:` and `span:`. A measure is
  **fixed** when it is made of numbers, of `let`s with a fixed value that the file sees, and of calculations between
  them (`+ - * /`): `BUTTON_WIDTH` and `88` are equal when the `let` is 88. A function is not evaluated. A measure
  that reads a parameter, a state or the variable of a `repeat` or a `for` is not fixed, and the shape is not compared.
  Only the names of the parameters of a component are its own: what a default value reads stays what it is.
- **Elements with a `size:` that are no shape:**
  - `row`, `column` without a `fill:`: they only lay out what they hold and draw nothing.
  - `group`: its `size:` is for whoever lays it out; it draws nothing of its own.
  - `popup`: a surface that opens; what is drawn is what it holds.
  - `particles`: `size:` is that of each particle, from birth to death.
  - `text`, `input`: `size:` is that of the letters.
- **Place.** Shapes and zones next to each other in one block, with the same written position (`at:` or `from:`) and
  the same size, are one place (fill, border, click zone). Without a written position each shape is its own place. A
  `repeat` or a `for` is one place.
- **Comparable drawing.** Fixed measures and either a `corner` that is not zero or at least two superposed elements (a
  zone counts). A plain rectangle, a dot and a single line are not counted.
- **Copied drawing.** The same kind, dimensions and `corner` at **three places or more** among the files one scene
  reaches, even in one file. Position, colour, outline, opacity and `show` may differ: they are told as what varies,
  with the state of the scene that the places read. When **one** generic or shared component carries the drawing, it
  is the original: its places are no copies, and it is told as a **candidate**. When **several** carry it, the drawing
  is copied: their places count with the others, and all of them are told as candidates.
- **Copied animation.** The same `prop`, `follow` and reset (`on … { name: value ~0ms }`) with the same spring, at
  three places or more. Only what belongs to the place is left out: the property itself, the parameters and the other
  names the component declares as parameters or properties, and the state and properties of the scene. A `let` is
  never left out: it is its value when that is fixed, and otherwise what it holds (a colour, a duration, a
  percentage, a call, another name), a `let` computed from a state not being a state; beyond the depth limits its name
  stays written. The answer does not depend on the order in which names are looked up. A name that nothing declares
  (`low`, `high`, `linear`) stays as written. It is listed and does not change the answer.
- **Answer**, for each scene and for the project (its main scenes, the gravest first):

  | Answer | When |
  |---|---|
  | absent | a drawing is copied and the scene reaches no generic component |
  | bypassed | a drawing is copied and there are generic components |
  | present | nothing copied, there are generic components |
  | not needed | neither |
  | to check | an import is not found (where the answer would be absent or not needed), or generated files hide a repetition |

- **Scenes that share no file** (modules of one repository) are never added up. A drawing copied in one group of
  scenes and also written in another is told in one line, and no merge is proposed.

A generated file is never counted in an animation, and its shapes are no copies. A scene tells at most five drawings
and five animations, the most copied first, then `and N more`; each place is `file:line` of its first shape, one line
for each file, and `line×2` when two places are on one line. The summary line is
`generic components: <answer> (<n> repeated drawings in <m> places, <g> generic components)`. When there is a first
step for the values, one line says that the step for components comes after it, because the lines will have moved.

## The second step: components

Given when the values need no step (`present` or `not needed`, nothing to delete) and the drawings are `absent` or
`bypassed`. One step at a time. Scenes set aside are never in it; when every scene of the project is set aside, or
when the command targets such a scene, it is judged as the others, as for the values.

- **Entries.** For each main scene, at most five drawings, the most copied first, then `and N more`. Drawings that
  are always at the same positions of the same blocks (the layers of one plate) are one entry, in the order they are
  written. A drawing told under an earlier scene is not told in full again: a reference names that scene and gives
  only the new places; a layer of that pile that no earlier scene told is an entry of its own. What is fixed and
  what differs count these new places too. For each: measures, places, what is fixed (goes into the component), what
  differs
  (parameters, with the value of each place when there are few and short), and the states read (passed by the
  caller). A measure written under several names is told with each, joined by ` or ` (never `/`, which divides); the
  values of layers one above the other are joined by ` and `. A layer that no earlier scene told, piled on a told one,
  says with which drawing and under which scene. A layer told by two earlier entries gives each only the places it
  told; a new place of such a layer goes to the first of them.
- **Destination.** A component is a destination only when it carries all the layers of the drawing and every place
  can call it, with an `import` if needed and never in a circle. Otherwise the step says why it is not.

  | When | Destination |
  |---|---|
  | a component carries the drawing and the places can call it | call it |
  | several do | a question, the default being the most called |
  | it is outside a library, another file needs it, it reads no state | move it into a library, then call it; several are a question too |
  | else, and there are generic components | a new component in a library of the folder with the most of them |
  | no generic component, all places in one file | a new component in that file |
  | no generic component, several files | a new library |

  Among the libraries of that folder, one that sees the names of every fixed value of the drawing comes first: for
  each layer of a place, all the names of one of its writings at some place, meaning the same `let` there as at the
  places. Layers one above the other each need their own value. The line then names the libraries ranked before it
  that lack some of those names. When none sees them, the destination stays the same and the step tells each name it
  does not see, where it is declared and what to do with it; when the name is already another `let` there, it says
  where, as the value has to be renamed or become a parameter. A value written without a name is always seen. The
  names are those that the drawing reads and that no block around it declares (a parameter, a turn variable, what
  `pages`, `windows`, `hints` or `mount … as` declares, a local `let` are not; a local `let` is followed to the names
  it reads itself), and a name that nothing resolves is never said unseen. A name that the library declares otherwise
  than by a `let` (`prop`, `spring`…) is a collision too. When two places write one name with two `let`s, each is
  compared.

  Generic components count for their folder whether or not they are in a library. The folder is one the scene
  reaches and that has a library the places can import without a circle; the line says why that library, and names
  the folders ranked before it that have no library to edit, or none that the scene imports. Those are told whatever
  the destination ends up being. A component that could only be moved, when another can be called, is cited too. When
  a component is moved, the files that call it count as places for the circle: they import its library too, scenes set
  aside included, or they would no longer compile. A new
  library goes in a folder named `components` (the whole name) that the concerned scenes reach, else in the folder
  of the places; `components/` is created only when two libraries are needed. Scenes that share no file follow the rule of the
  values: their libraries stay inside the folder of their group (`a/components.plm` and `b/components.plm`), and a group
  whose folder is the root of the project follows the same rule, unless another such group needs a library too: both
  then go to `components/`.

- **With it:** the imports to add, the gestures in order (one set to call a component, one to make one), the rules
  of the language that the step needs (checked with `pleamar --check`,
  [language reference](https://github.com/k4ditano/pleamar/blob/main/docs/11-language-reference.md)),
  the questions of meaning with their default, the checks (text, images, this map, the checks of the project) and
  when the step is done. The name of a component is asked only when one is to be written. The scenes to film are
  those with places to replace, new places of a drawing told above included. The linter cannot know what was left on
  purpose: a later run tells it again.

## The last three stages: assembled pieces, pages, finishing

Information only, like the rest. Each stage has one line, its answer and its number: the line numbers of a later stage
change when an earlier step is followed. Only the first stage that is `absent` or `bypassed`, once the values and the
components are settled, gives its step. Tests, examples and prototypes do not count; scenes that share no file, and
generated files, follow the rules of the first two stages.

- **Assembled pieces (step 3).** The same sequence of calls to two different components or more, next to each other in
  one block, in the same order, at three places or more. Arguments are not compared: they are the future parameters, and
  those that vary are told. Components of the engine count like the others. A sequence inside a longer one at the same
  places is told once, the places written in the body of an original included: that body does not tell a part of its
  sequence again, even when the original sequence is itself not told for lack of places outside it: a part of it
  comes out only when it has places of its own beyond those. `absent`: no shared component calls others; `bypassed`: some do. A component is the original of a
  sequence, which the places then call, only when its body writes that sequence and nothing else that is seen or acts
  (no other call, shape, zone or rule; `let`, the properties `size`, `gap`, `align` and `padding`, and a `row`,
  `column` or `group` around, with at most its name, do not count), and when each argument of each place, and of the
  body, is taken from one of its parameters or written alike at every place and in the body. That holds for what varies,
  for what is the same everywhere, and for what only the body or only a place writes. A component is **near** when its
  body writes the sequence and nothing else, one argument at least of what varies between the places is taken from one
  of its parameters, and other arguments are not covered: it is not an original, where it writes the sequence counts as
  a place, the component is to be written as usual, and a note says the doubt: ``note: `X` writes only this sequence,
  with its own values for: …; if it plays the same role, give it these parameters (present value as default) and call
  it instead of writing another`` (five arguments at most, then `and N more`; in the `notes` of the entry in JSON). In
  any other case there is neither, and where that component writes the sequence counts as a place, as when several write
  it. With an original, the destination and the imports are those of its file, and a sequence whose original cannot be
  imported (a circle, or a file that no step changes) is told as left and not proposed. For a new library, each `import`
  line to write in it is given; the engine's components need none.
- **Which sequences are told.** They are taken in order, the most places first, then the longest.
  - One sequence for one group of lines. A sequence is folded into those already kept when fewer than three of its
    places are free of any call of a kept one. The kept sequence names the calls of the cuts folded into it. One that
    keeps three places of its own stays, with all its places. A sequence with an original is never folded into one
    without. One line of the text counts the folded cuts and names each with the sequence that holds it, five at most;
    the line of a sequence left on purpose names its own.
  - Two scenes that share a file are sorted together: a sequence is told once, with the places of both. Tests,
    examples and prototypes are sorted apart. A scene that writes only a folded cut lists the sequence kept in its
    place, on purpose: otherwise the answer of that scene would forget the repetition. So `scenes[].sequences` holds
    the places of all the main scenes that share the sequence.
  - Strokes only. A sequence whose components all draw only strokes is counted in one line and not told. Such a body,
    calls followed, writes only `arc`, `line` and `path` (without `close`), `let` and `repeat`. A text, an image, a
    `box`, a zone, a rule, content between braces, a component of the engine or one that is not found: the sequence
    is told.
  - Left on purpose. `// pleamar-lint: allow repeated-sequence -- <reason>` on the first line of a place of the
    sequence, or just above, sets the whole sequence aside. One line gives its reason and where the comment is. A
    comment that leaves no sequence told here is said by `--structure`.
  - When nothing is left, step 3 is not given.
- **Pages and scenes (step 4).** A file that writes several pages in place (a `page` block of `pages`, or a `surface`
  or `popup` block that draws something itself) **and** has more than 1000 lines of code (neither blank nor only a
  comment). A `surface` or `popup` whose drawing comes from its `page` blocks alone is not counted. The threshold was fixed before any trial, as the default of Pylint for a module (`max-module-lines`).
  `absent`: the scene has no `part` and mounts no piece; `bypassed`: it has some. Blocks shown by different values of
  one name (`show: tab == 1`) may be pages too: that is told as a doubt and not counted. The step proposes one cut at a
  time, into a `part` and an `include`, never of a block that holds other counted pages: the long files are looked at in
  order, up to the first that has a block to cut. It gives the exact
  `include` line to write; the new part needs no `import`.
- **Finishing (step 5).** The copied animations and the repeated drawings, as
  [Drawings and animations](#drawings-and-animations) finds them: nothing more is counted.

A step says its goal, the files and lines, what is fixed and what varies, the destination, the gestures in order, the
rules of the language it needs, the questions with their default, the checks and when it is done (in steps 3 and 5,
what is left with its reason noted counts as done). Five entries at most
for each scene, then `and N more`.

The destinations of steps 3 and 5 are never in the folders of a test, an example, a prototype, a generated file or
another group of scenes, and so are the `widgets` and `pages` folders they reuse.

A stage that is `to check` stops the later ones: the text then names the first one, in the order of the steps (`nothing
to propose until …`, `values` for the values, `generic components` for the drawings) and says what to check first.
Finishing takes over from pages only when no long file has a block that can be cut alone. A stage whose entries are all
`left as it is` gives way to the next one, which keeps those lines. An animation is compared by the state it reads only:
with none, what varies is `not compared: read the places`, and with one, the state is followed by `not compared further:
read the places`. Under the three lines, only the scenes that are `absent`, `bypassed` or `to check` for pieces or pages
have their line; the others are counted (`N other scenes: no piece to assemble, no page to move`); tests, examples and
prototypes are counted apart (`not told, see the JSON`).

## JSON

`--structure --format json` writes one object on one line: `format_version` (1; raised when a field is removed,
renamed or changes meaning), `version`, `answer`, `sorts` (answer, names and common values with their places),
`scenes`, `duplicates` and `overrides` (`name`, `path`, `line`, `spring`, `value`, `common_path`, `common_line`,
`common_value`), `unnameable`, `component_instruction` (`null` unless the second step is given: `scenes`, each with
`name`, `path`, `pieces` of `shape`, `places`, `fixed` (`property`, `values`: each writing), `parameters`
(`property`, `values`: for each place, its writings), `state`, `destination` (`kind`: `call`, `generic folder`,
`same file` or `library`, `candidates`, `passed_over`, `without_library` (the folders with generic components where the
scene imports no library that can be edited, `""` being the root of the project; both lists are given whatever the
kind), `unreached` (`folder`, `libraries`: for those folders, the libraries that could be edited and that the scene
does not import; only when there are some) and `without_values` when a library lacks names that the values read),
`moved` (`component`, `unseen_by`,
`others`), `refused`, `unseen` (`name`, `path`, `line`, and `taken` (`path`, `line`) when the name is another `let`
there), `piled` (`shape`, `scene`; only when there are some) and `importers`, `again` (`shape`,
`scene`, `places`) and `more`; then `check`, `filmed`, `known_names`,
`unchecked`, `left_aside`), `instruction` (`null` when there is no first step; its values carry `provisional`,
and it has `duplicates`, `known_names`, `unchecked`, the files that a scene to check reads, and `left_aside`, the
files set aside that write cited values, each with its count of places, and `apart`, the values that have an entry
for each group of scenes that share no file, and `same_names` when a scene set aside would get a moved name twice),
`units`, `doubts`, `components` (`answer`,
`repeated`, `places`, `generic`, `apart` and `scenes`, each with `name`, `path`, `aside`, `answer`, `drawings` with
`shape`, `places`, `varies`, `state` and `candidates`, and `animations` with `spring`, `places` and `state`; every
drawing is there, not five), and
`text`: every line of the text output, without its indentation, and `later` (the last three stages: `assemblies`
(`answer`, `sequences`, `scenes`), `pages` (`answer`, `files`, `scenes` with their `files` and `doubts`), `finishing`
(`answer`, `animations`, `drawings_left`), `to_check_first` (the stage that stops the others, or `null`) and `step`,
`null` or with `step` (3, 4 or 5), `scenes`, `check` and `left`; an entry also has `writes`, the `import` lines of the
destination, and `original`). `assemblies` also has `strokes_only` (a count), `left_on_purpose` (`calls`, `places`,
`folded`, `reason`, `path`, `line`) and `unused_markers` (places of the comments). `assemblies.sequences` holds each
sequence once, with `folded` (the calls of each cut folded into it), `original` (the component to call, or `null`) and
`near` (`null`, or the `name` and `own_values` of the component that writes only this sequence with values of its
own), whether step 3 is given or not. Places are one entry each, not grouped. In a piece, `parameters.values` may be
longer than `places`: `places` lists those of the scene that tells the entry, and `values` also those that later
scenes add (`again`), because the component takes a parameter for them too. `layers` is told under [Layers](#layers).

## What the map says

- A **unit** is a `component`, a `part`, or the root of a `scene`. Two units of the same name in two files are two
  units; the path is then written after the name.
- The project is read from each `scene`, through `import` (with or without `as`), `import scene`, `uses scene`,
  `include`, `mount` and `lib:`
  ([language reference, §5 to §5.2](https://github.com/k4ditano/pleamar/blob/main/docs/11-language-reference.md)).
- First a summary: how many scenes, components and parts, the components by role, the unresolved calls and, counted
  apart, the names that may be of the engine's library.
- Then for each scene, in this order: generic components, shared components, components of one caller (or none), then
  parts and the root. They are grouped by folder; each line gives the name, `file:line` and the role. A unit that an
  earlier scene already showed is only counted.
- Then what no scene reaches, the totals, the unresolved calls and the names that may be of the engine's library. At
  most five callers and five names used are written on a line.

## Layers

After the map, a short `layers` block gives, for each common folder, the order deduced from the calls, from the bottom
up (stages without an order between them share a rank), then the pairs whose direction is shared and the circles
(among those that share their weakest step, the shortest through each stage that is on one). The rules of the
deduction are those of [`layer-call`](rules.md#layer-call):

```
layers, from the bottom up
  src/View/: Theme < Component < Widget < Layout, Page
    shared: `Page` and `Layout` call each other (links: 2 and 1)
    loop: Component → Widget → Theme → Component
```

Without two stages that call each other: `layers: none (no folder calls another)`. In JSON, `layers` is a list of
`folder` (`""` for the root), `order` (ranks from the bottom, each a list of stages), `shared` (`from`, `to`, `links`,
`back`), `loops` (each a list of stages, in the order of the calls) and `written`.

An order [written in the configuration](rules.md#a-written-order) is told as `(written)`, followed by what the calls do
against it, with both counts, instead of the pairs and the circles. In JSON, `written` is then the list of these
(`from`, `to`, `same_rank`, `links`, `back`, or `unplaced`), and `null` for a deduced order. Only the `.plm` are read
here: the `require` between folders are judged by `layer-call` alone. When the exceptions between two stages reach
`max_exceptions`, those of the `require` included, the question about the order is a note of the configuration.

```
  src/View/: Theme < Component < Widget (written)
    against the written order: `Component` calls `Widget` (links: 1, the other way: 71)
```

**The proposed order.** After the folders, one block gives the order to write for each common folder that has none, as
TOML ready to be copied; nothing is written in the project. It is the order of the target (see
[the foundation](#the-foundation)), not a copy of what is there:

- the calls decide wherever they go one way; elsewhere the stages go from the most generic to the most specific, by what
  the target puts in them;
- a folder of the target that is not made yet is in `planned`;
- what the facts do not settle is a question in a comment: two stages that call each other, a circle, a folder that
  holds scenes beside shared pieces, a call that goes against the target;
- when no folder calls another, a comment says that the order is only that of the practice `generic-to-specific`; when
  everything has the same rank, that there is no order to write yet.

In JSON, `proposed` is a list of `folder`, `stages`, `planned`, `called` (whether calls support the order) and
`questions`.

## Folders and their names

After the layers, a `folders` block reads the names of the files and what each folder directly holds:

```
folders: 1 fault, 1 note
  fault: `addons/`: its folders are written in 2 ways: 4 with hyphens (news-weather, …), 1 with underscores (_template_drawer). Fix: choose one way for all of them
  note: `./`: holds 1 scene (Shell) and 135 components that other folders use (Card, …): two roles for one name
```

A **fault** is a matter of writing:

- names of one folder that differ only by their case, whatever the files;
- neighbours written in several ways (hyphens, underscores, `camelCase`, `PascalCase`): the folders that hold `.plm` or
  `.luau` files, the `.plm` files, the `.luau` files. A lowercase word goes with every way but `PascalCase`. A first
  `_`, a language code (`pt_br`), a name in capitals (`README`) and a mix of ways count for nothing. Tests, examples,
  prototypes, hidden folders and files written by a program are left out.

A **note** is a fact worth knowing, not a fault:

- a folder that holds a scene and components called from other folders;
- components called from two other folders or more, kept in at least two folders where less than half of the pieces
  serve another one;
- a folder named `pages` where more than half of the pieces are components called from two other folders or more; a folder named
  `theme`, `components` or `widgets` whose called components serve no other folder.

No note is given when the configuration ignores a file that a scene reaches: calls would be missing. With nothing to
tell: `folders: nothing to say of their names and of what they hold`. In JSON, `folders` holds `faults` and `notes`; each has a
`kind`, its `folder` (`""` for the root) and every name.

## The foundation

Right after the summary, a `foundation` block gathers the answers about the values, the drawings, the calls between
folders and the names into one verdict. It asks nothing new and gives no mark:

```
foundation: to rebuild (3 main scenes: 2 to rebuild, 0 to improve, 1 sound, 0 to check)
  to rebuild: 17 repeated text sizes on 427 lines, and no text size has a name; 2 scenes (Bar, Draw); practice named-values
  what to aim at, from the bottom up: a proposal, in the order of generic-to-specific; the calls between folders go one way (see `layers`), which does not make that order right
    values: `common/theme.plm` (new)
    generic components: `components/` (new)
    scenes and their own pieces, where they are: `./`, `scene/`
  first: step 1 below, and nothing else; then run again
```

| Verdict | Of a main scene | Of the project |
|---|---|---|
| to rebuild | a sort of values or the generic components are `absent`, or it uses a folder that is in a circle of calls, or one of two folders that call each other with no usual way (more than 1 link in 5 goes against the others) | more than half of the scenes that could be judged are |
| to check | none of this, and an answer is `to check` | the scenes that could not be judged may change the verdict, or there is no scene |
| to improve | none of this, and an answer is `bypassed` | a scene is `to rebuild` or `to improve`, or a folder or file has a fault of writing |
| sound | none of this | none of this |

Each fault is told once with what is seen, its scenes and [the practice](practices.md) it goes against; the missing,
ignored and generated files that leave a scene `to check` are named. The notes about folders change no verdict.

**What to aim at** is only told when the project is `to rebuild`: the files or folders of each stage, `(new)` when they
do not exist, and the components to move there because pieces of two other folders or more call them. A stage with
nothing to hold is left out. The order is that of the practice `generic-to-specific`, given as a proposal: calls that
all go one way show what the project does, not that it is right, and calls that contradict each other give no order.
A role goes to the folder that already holds it for more than half of its pieces, else to one with the usual name,
else to a new one. The linter writes nothing.

Only the first step is told: the values, then the components, then the calls that go back up, with their places; the
last three stages wait for those calls. Files that require each other in a circle are not seen here: the rule
[`file-dependency`](rules.md#file-dependency) tells them, and the engine refuses a circle of `import`.

In JSON, `foundation` has `verdict`, `scenes` (`name`, `path`, `verdict`), `reproaches` (`kind`, `verdict`, `sort` for
values, `folders` for calls, `repeated`, `lines`, `scenes`, `practice`), `folder_faults`, `to_check` and `target`:
`null`, or `practice`, `calls` (`none`, `one way`, `contradicted`), `stages` (`role`, `places` with `path` and `new`,
`pieces` with `name`, `path`, `line` and `to`) and `first` (`step`: 1, 2 or `null`; `calls`: the places to undo), `null`
when something has to be checked before. Every name is there.

## How a role is deduced

| Role | When |
|---|---|
| generic | at least two distinct units call it, and it uses no state of a scene |
| shared | at least two distinct units call it, and it uses state of a scene (the names are given) |
| only called by X | one unit calls it. This is not a fault |
| never called | no unit calls it. In a folder that a `pleamar-lib` manifest declares, it may be there for other projects; in a file that a scene reaches, it is dead code; else no scene reaches it (the line says whether that file is a library) |

**State of a scene**: a name that the scene (its files that are not libraries) declares and that holds something
that changes: `fact`, `prop`, `pose`, `model`, `text`, `image`, `event`, `measure`, `hints`, `pages`, `gesture`, a
zone, `windows`, a `service` (its name after `as`, else the name of the service: `bluetooth.on`,
`audio.level.level`), a `mount` with `as`, and a `let` that reads one of these. A constant `let`, a name of the
component's own library and a name that always exists are not state. The state of another library that the scene joins
(`Clock.seconds`) is state too, unless the component's file imports that library itself, directly or not.

**Using it** is any of these, and one is enough for a component not to be generic:

- reading it;
- writing it (`open = 1`, `open += 1`, `slide: 1` in a rule, a layer or a gesture, `follow`, `toggle open`);
- emitting one of its events (`emit done`);
- listening to it (`on done`, `on change open`, `on press stage` with a zone of the scene).

What the component receives as a parameter or declares itself does not count.

## Unresolved calls

A call is linked to a component only when the files say which one: the file is missing, no file declares the name,
the files that declare it are not imported there, or several declare it. Such a call is listed at the end with its
`file:line` and counted; it is never guessed. The names of the libraries built into the engine (`pleamar:ui`) are
not known here: their calls are listed and counted apart.

## Limits

- The role is read from the code as it is now. A component meant to be generic that is called once is told as of
  that caller.
- Only what a component uses itself counts: not what the components it calls use.
- A value of a choice that has the name of a state (`page == drift`, with a `model drift`) is listed as used.
- What the engine publishes under the name of a surface, a layout or an input (`panel.width`, `list.scroll`) is not
  counted as state.

## The configuration

Each project writes its rules in its `config.toml`, and a file that starts on wrong bases could mislead the project.
`--structure` therefore judges it too. It is information, never a fault: nothing changes in `--all`, in the exit codes
or in the format of the file, and the linter never edits it. Without a `config.toml`, one line says so.

### Ignored files

`[project] ignore` is respected, but what it takes away is said: the summary gets
`<n> files ignored by the configuration, <m> of them reached by a scene`. When a main scene, ignored or not, reaches an
ignored file, the answers that depend on it are `to check` (`present` and `not needed` too, as well as those a missing
file opens), for that scene and for the project. When this changes an answer, a line says so before step 1. When only a
scene set aside (test, example, prototype) reaches it, a note says so and the answers of the project do not change.
Ignored files that nothing reaches change nothing. An ignored scene inside a folder whose name starts with a dot belongs
to a tool, not to the project: it is counted and changes no answer. A file of such a folder that an analysed scene
reaches counts like any other. An ignored folder or file that cannot be read is noted: the answers do not take it into
account.

### Remarks

Each remark gives `config.toml:line`, what is seen, why it counts and a correction. Ten at most, the gravest first
(what distorts the analysis, then what hides, then what freezes), then `and N more`.

- **Distorts**: ignored files that a main scene reaches.
- **Hides**: `ignore` leaving out every file that a rule reads (the line is that of `ignore`; an ignored file of a
  folder whose name starts with a dot is one of them only when an analysed scene reaches it, or when nothing else
  answers to patterns that are not all `**/*.<extension>` with the extensions of `--init`); a rule turned off; a rule
  whose `files` matches no file of the project; a pattern ending with `*.<extension>` whose extension no file of the
  project has and that the configuration of `--init` does not write; a rule whose `exclude` takes all its files away, or
  9 in 10 or more of 10 files or more (both numbers are told); the number of faults noted in the baseline, by rule (a
  rule that is no longer in the configuration has no line). A rule whose patterns are `**/*.<extension>`, with the
  extensions of `--init` only, and whose kind of file the project does not have at all is only noted, without any
  correction.
- **Freezes**: a limit (`max_lines`, `max_depth`, `minimum_files`, `minimum_lines`, `minimum_tokens`) beyond twice
  the default of its rule; a value of `allowed` of `literal-outside-let` that the values find repeated (said as a
  doubt); an option or a message that names a `.plm` or `.luau` file the project does not have (the end of a pattern,
  such as `*Test.luau`, an absolute path, a path in `~/` and one that starts with a variable, such as `$HOME/a.plm`,
  name none).

### Kinds of rules that are not named

A kind of rule checks nothing until the configuration has a rule of that kind, so a new version of the lint changes no
project by its new kinds. One line gives those that no rule has, by its name or its `kind`; a rule turned off with
`enabled = false` counts as named. [rules.md](rules.md) says what each one checks.

### Kept on purpose

A remark is a choice when a comment is written on the line it is about, just above it, or above the header of its
rule: it is then only counted (`N kept on purpose, with a comment`). This never applies to ignored files that distort
the analysis.

In JSON, the same is in `configuration`: `path`, `found`, `ignored_files`, `reached`, `remarks` (`line`, `null` when
the configuration has no line for it, `seen`, `why`, `fix`), `more`, `kept`, `notes`,
`unnamed_kinds`. Each entry of `scenes` gives in
`ignored` the ignored files it reaches.
