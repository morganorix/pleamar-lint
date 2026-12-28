# Rules

Every rule reads only the files given by its `files` setting ([config.md](config.md)). A finding is one line:
`file:line: rule: message`. A rule that cannot tell asks instead: `to verify (level): file:line: rule: message`
([config.md](config.md), "Doubts").

## Levels

The default level of each rule, which its `level` setting replaces ([config.md](config.md)):

| Level | Rules |
|---|---|
| `critical` | `injected-command`, `undeclared-write`, `unsafe-script`, `unsent-event`, `written-secret`; also what is badly written ([`syntax`](#syntax)) |
| `high` | `body-shape-property`, `captured-name`, `declared-names`, `luau-global`, `luau-types`, `scene-check`, `shell-check`, `suspicious-code`, `unguarded-control` |
| `medium` | `accessible-control`, `duplicate`, `file-dependency`, `forbidden-pattern`, `function-length`, `idle-property`, `layer-call`, `literal-outside-let`, `missing-keyboard`, `missing-permission`, `nesting-depth`, `redrawn-motion`, `redrawn-shape`, `refused-argument`, `same-value`, `similar-code`, `unknown-name`, `unused-name`, `unused-permission`; also the findings of the linter itself (`exception`, `baseline`) |
| `low` | `abbreviation`, `comment-language`, `header-comment`, `name-style`, `whitespace` |

## Exceptions

`pleamar-lint: allow <rule> -- <reason>` in a comment of the faulty line, or of the line just above
(`//` in `.plm`, `--` in `.luau`, `#` in `.sh`). The reason is required. A marker without a reason, or naming an
unknown rule, is itself a finding of the rule `exception`.

A marker that silences no fault is a finding of `exception` too (`exception for `<rule>` silences no fault: remove it`), but
only when the rule it names judged that file in this run. A marker naming an unknown rule is refused as before; one
naming a rule that is disabled, or that does not read the file (`files`, `exclude`), is left alone: nothing proves
it useless. A rule comparing several files judges its markers after the comparison.

`repeated-sequence` is no rule: it leaves a sequence of calls that `--structure` would tell
([structure](structure.md#the-last-three-stages-assembled-pieces-pages-finishing)). The reason is required, and no rule
of a project may take the name. A check accepts the marker, never says it useless, and `--fix` keeps it;
`--structure` says which one leaves no sequence told here.

```
grid { columns: 8 }   // pleamar-lint: allow literal-outside-let -- the language wants a literal
```

## syntax

**Purpose:** a file badly written, which the engine refuses or whose logic stops. Always on, without a table in the
configuration: `syntax` is a reserved name. It reads each `.plm` and `.luau` file that one rule at least reads. The line
gives the place (line and column), what is wrong and what to write. Only one place is told, since what
follows is often its consequence: the first one (in a `.plm`, the first one that no exception allows). A
[baseline](baseline.md) never notes it.

- `.plm`: a **fault**. Told: a `{`, `(` or `[` that is not closed, a `}`, `)` or `]` that closes nothing, a text without its
  closing quote, a property without a value, a character unknown to the language, a colour that has not 3, 4, 6 or 8
  digits. The engine checks more: `pleamar --check` stays the last word. When a value is a blank such as `{{W}}`, that is
  what is told: a template that a program fills is left out with [`[project] ignore`](config.md).
- `.luau`: a **doubt**. The rules judged the file in part only: it has a syntax error, or it is more than the reader
  of Luau knows (about 60 blocks or chained operators inside one another, or a newer way of writing).

Faulty:
```
scene Bar {
    surface { size: 100, 30 }
    let gap = (4 + 2
}
```
`bar.plm:3: syntax: column 15: this `(` is not closed: write the `)` that is missing after it; the engine refuses the scene`. Correct:
```
scene Bar {
    surface { size: 100, 30 }
    let gap = (4 + 2)
}
```

## whitespace

**Purpose:** no tab character and no trailing space on any line. **Options:** `tabs` (default false):
with `options = { tabs = true }`, tabulations are allowed, except at the end of a line. In a `.luau` file, a
tabulation inside a long text (`[[...]]`) belongs to the value of the text and is no finding; a space at the end
of one of its lines is.

Faulty (`␉` is a tab, `·` a trailing space):
```
␉echo start
echo end·
```
Correct:
```
    echo start
echo end
```

## literal-outside-let

**Purpose** (`.plm`): sizes and values live in named `let` constants. A number outside the allowed values, or any
percentage, is a finding unless it belongs to a `let` or `spring` declaration. The scene is read as the engine reads
it: a declaration goes on over the lines of its parentheses, and what follows it on the same line after `;` is
judged. Durations (`250ms`, `2s`) are allowed
anywhere; a number with `px` or `deg` is allowed when the number alone is (`0px` with `0`); `.7` and `0.7` are
the same number for `allowed`. Quoted text and `//` comments are ignored. A number glued to a letter, a digit, `_`, `.` or (before it) `#` is not
a number (`w2`, `1.2.3`, `#202020`).

**Options:** `allowed`: numbers allowed anywhere, written as in the source (default: none).
```toml
[rules.literal-outside-let.options]
allowed = ["0", "1", "2", "0.5"]
```
Faulty:
```
box { from: 0, 0; size: 12, 40 }
```
Correct:
```
let card_width = 12
spring soft = 300, 20
box { from: 0, 0; size: card_width, card_width }
```

## luau-global

**Purpose** (`.luau`): no global variable. At the top level of a line (no indentation), an assignment to a bare
name (`count = 1`), a global function (`function run(`), or any use of `_G`, is a finding. Strings (long ones too) and
comments are ignored. A name declared `local` at the top level above is no global (`local f = nil`, then
`f = function() ... end`). **Options:** `globals` (names shared on purpose between files, e.g. `["sharedState"]`).

Faulty:
```
count = 0
function run()
end
_G.state = {}
```
Correct:
```
local count = 0
local function run()
end
```

## function-length

A Luau function is too long to be read at once. Faulty (with `max_lines = 2`):

```luau
function Feature:hold()
    local first = 1
    local second = 2
    return first + second
end
```

`a.luau:1: function-length: `Feature:hold` holds 3 lines (2 at most): cut it into smaller functions`. Correct: the same function with two lines.

Option: `max_lines`, 40 by default, an integer of 1 or more.

The length is the number of lines strictly between the line of `function` and the line of its `end`,
blank lines and comments included. Measured: `function a.b:c()`, `local function`, and a function stored in
a name, a field or a key (`local f = function`, `t.f = function`, `{ f = function … end }`). A function given
as an argument or returned by `return` is not measured apart: its lines count in the one around it. A named
function defined in another is measured apart, and its lines count in the other too. In `a, b = function … end,
function … end`, only the first is measured. A file that cannot be read whole
is not measured: [`syntax`](#syntax) says where it stops.

## nesting-depth

A function opens too many blocks inside one another. Faulty (with `max_depth = 1`):

```luau
function Feature:hold()
    for _, item in self.items do
        if item.shown then
        end
    end
end
```

`a.luau:3: nesting-depth: `Feature:hold` nests 2 levels (1 at most): leave early, or move the inner blocks to a function`. Correct:

```luau
function Feature:hold()
    for _, item in self.items do
        self:show(if item.shown then item else nil)
    end
end
```

Option: `max_depth`, 3 by default, an integer of 1 or more.

The level is the number of blocks open in the body of a function: `if`, `for`, `while`, `repeat`, a lone
`do`, a function (with or without a name) defined inside. `elseif` and `else` stay at the level of their `if`;
the `do` of a `for` or a `while` adds nothing. An `if … then … else …` expression has no `end` and does not
count. One finding for each block that crosses the limit, on its opening line, not for the blocks inside
it; it names the outermost function. Code outside any function is counted the same way, from 0. A file that
cannot be read whole is not measured, as in `function-length`.

## suspicious-code

**Purpose** (`.luau`): Luau statements that do nothing or are most likely wrong.

What the linter of luau-lsp says outside strict mode is left to `luau-types`, so that nothing is said twice. Of the
cases below, and of their neighbours, it only says `not a == b` (`ComparisonPrecedence`): this rule does not.

Fault: a value assigned to itself, also as one value of a list. A declaration (`local x = x`), a key of a table and
anything that holds a call (`t[f()] = t[f()]`) are not.
```luau
self.x = self.x     -- faulty
self.x = other.x    -- correct
```
```luau
a, b = a, c         -- faulty: `a`
a, b = b, a         -- correct
```
Fault: a block of `if`, `elseif`, `else`, `for`, `while` or `repeat` with no code and no comment. An empty function
and an empty `do … end` are not. A loop whose condition does all the work needs its comment.
```luau
if ready then end                    -- faulty
if ready then start() end            -- correct
```
```luau
while editor:undo() do end           -- faulty
while editor:undo() do --[[ all ]] end  -- correct
```
Doubt: a value compared with itself by `==` or `~=`. The priorities of the operators are read: `a + b == b` and
`x.a == a` are not doubts. Nor is the usual test of "not a number", on a name alone: `v ~= v`, or `v == v` beside an
`and` (`type(v) == "number" and v == v`).
```luau
if a == a then stop() end            -- doubt
if a == b then stop() end            -- correct
if v ~= v then v = 0 end             -- correct
if a.b ~= a.b then stop() end        -- doubt
```
Doubt: `/`, `//` or `%` (and `/=`, `//=`, `%=`) by the number zero.
```luau
local ratio = width / 0              -- doubt
local ratio = width / height         -- correct
local infinity = 1 / 0 -- pleamar-lint: allow suspicious-code -- meant
```
Fault, only with `unused_parameters = true`: a parameter that its function never reads and whose name does not
start with `_`. As `args: after-used` of ESLint, only the parameters after the last one that is read; the implicit
`self` and `...` never. A parameter that is only written is not read.
```luau
on("drop", function(data, mime) use(data) end)    -- faulty: `mime`
on("drop", function(data, _mime) use(data) end)   -- correct
on("drop", function(data, mime) use(mime) end)    -- correct: `data` comes before a read one
```
**Options:** `unused_parameters` (default `false`).

Exception: `-- pleamar-lint: allow suspicious-code -- reason` on the line or the line above.

## shell-check

**Purpose** (shell scripts): runs [ShellCheck](https://www.shellcheck.net) on each file, following the files it sources
(`-x`: `. ./lib.sh`, `. "$(dirname "$0")/lib.sh"`, or a `# shellcheck source=lib.sh` line; a path whose end is in a
variable is not followed). `.shellcheckrc` files are not read: use the options below, the same on every machine.
A finding says `SCxxxx` and the text of ShellCheck.
**Options:** `severity` (`error`, `warning`, `info` or `style`; default `warning`), `shell` (the dialect of the files
with no `#!` line; a file with one keeps its own), `exclude_codes` (codes such as `"SC2034"` left out).
The program is looked for in `vendor/<platform>/` of the skill, then in `PATH`; see [vendor/README.md](../vendor/README.md).

Faulty (`severity = "info"`):
```
x=$1
echo $x
```
Correct:
```
x=$1
echo "$x"
```
Exception: `# pleamar-lint: allow shell-check -- the value is a number` on the line or the line above.
Missing program, failure or unreadable output: one error line and exit code 2, never a green run.

## scene-check

**Purpose** (`.plm`): runs `pleamar --check` (the program of `PLEAMAR`, else of `PATH`) on each scene, and says what it says,
in the file and on the line that it names. It acts only once `config.toml` names it: a project that already checks its
scenes otherwise does not need it. An error is a fault. What the engine only notes (a `let` that hides a fact, a
`clip` loose in the scene) and its warnings about the logic are questions, which fail nothing.
A `part`, a `library` or a `shared` file is not checked alone, but through the scenes that bring it: one that no scene
brings is not checked at all. A fault that two scenes find in it is told once. **Give the rule all the `.plm` files, with the Luau files of the logic:** `files = ["**/*.plm", "**/*.luau"]`.
What the engine says of a file that the rule does not read is told on the first line of the scene (``in `lib/bar.plm:3`: …``),
and a change of that file alone does not run the rule.

**Limits:** nothing is kept between two runs, since the engine also reads libraries outside the project; it has a cache of
its own. A scene that needs a file made at installation is refused where that file is missing: leave it out with
`exclude`; so is one that writes its paths for another place, since the engine does not know
[`[[project.installed]]`](config.md). A scene on which the engine stops is told in one line, the others are judged all the same, and
the run ends with exit code 2. The texts without a translation are not said, nor what only `--check-html` finds.
**Options:** none.

Faulty:
```
scene Bar {
    surface { size: 10, 10; anchor: topp }
}
```
Correct:
```
scene Bar {
    surface { size: 10, 10; anchor: top }
}
```
Exception: `// pleamar-lint: allow scene-check -- reason` on the line or the line above.
Errors are as for `shell-check`: without `pleamar`, or when it dies, one error line and exit code 2.

## luau-types

**Purpose** (`.luau`): runs [luau-lsp](https://github.com/JohnnyMorganz/luau-lsp) on each file against the Luau
definitions of a scene, written by `pleamar --luau-types` (the program of `PLEAMAR`, else of `PATH`) into the cache
folder of the repository, never into the project. An unknown event (`emit("inexistant")`) or a value of the wrong type is
a finding, said as `Name: text` on one line (cut at 160 characters). A name of a fact that the scene does not declare is
not seen: the definitions let any name through. When the engine leaves out the functions of the live documents
(`html.post`, `html.theme`, `html.restart`) or the row of an event (`emit("tell", data, row)`), the rule adds them.

**Strict mode:** outside strict mode luau-lsp checks little, so most type errors are not seen. A file is strict when its
header (the comments before the first code) says `--!strict`. When the header gives no mode, the settings files decide,
as `luau-lsp analyze` reads them, from `/` (also above the project) down to the folder of the file; the nearest one that
gives a mode wins. They are `.luaurc` (`"languageMode": "strict"`; `//` comments and trailing commas are accepted,
`/* */` is not), `.robloxrc` (read only when the folder has no `.luaurc`) and `.config.luau`
(`return { luau = { languagemode = "strict" } }`; in one folder `.luaurc` wins over it). `--!nonstrict` and `--!nocheck`
in the header win over any settings file.
When some files are not strict, the rule asks one doubt, on the first of them: how many of its files are not in strict
mode. A file whose settings cannot be read here (a `.config.luau` that computes its value, a `.luaurc` with an unknown
key or a syntax not listed above) is counted as of unknown mode. A `.config.luau` is not counted as a file.

**Limit:** the definitions of the engine say that `require` returns `any`: even in strict mode, a value that comes from
another module is not checked.
**Options:** `scene` (required, e.g. `"menu.plm"`), `ignore` (names of diagnostics left out, e.g. `"SameLineStatement"`),
`globals` (globals that one file of the scene sets and others use, e.g. `["sharedState"]`: each file is checked alone, so
they would be said unknown, or unused where they are set), `ask_strict` (default `true`; `false`: no doubt about strict
mode). `luau-global` has its own `globals`.

Faulty:
```
--!strict
emit("inexistant")
```
Correct:
```
--!strict
emit("go")
```
Exception: `-- pleamar-lint: allow luau-types -- the engine accepts it` on the line or the line above.
Errors are as for `shell-check`: the findings of the other rules are shown first, then the error line, exit code 2. The
definitions are made again only when a `.plm` file, the logic next to the scene (`menu.luau` for `menu.plm`) or the program
`pleamar` changed. See [scope.md](scope.md) for what is kept between runs.

## Generic kinds

The kinds below have no fixed name: a project declares as many rules of each kind as it needs, each under its own
name and with its own `message`, by giving `kind` ([config.md](config.md)). Patterns use the syntax of the Rust
`regex` crate (no look-around); write them as TOML literal strings (`'...'`, or `'''...'''` when they hold a `'`).
`comment`, where given, is the token from which the rest of a line is ignored (`"//"`, `"--"`); without it the
whole line is read.

With `comment = "--"` (Luau), the long strings (`[[ … ]]`, `[==[ … ]==]`) and the block comments (`--[[ … ]]`) are
not code either, over as many lines as they take; findings keep their line numbers and quoted strings are still read.
This holds for `forbidden-pattern`, `declared-names` (`declaration_comment` in the references), `duplicate`,
`similar-code` and `name-style`; `same-value` does it by the extension of the file, `header-comment` with
`comment_token`. **Limit:** without `comment`, `forbidden-pattern` reads everything, comments and long strings
included, so that a rule may search the comments themselves.

## forbidden-pattern

**Purpose:** a pattern that must not appear in the files of the rule. "Only in this file" is the same rule with that
file in `exclude`; "this layer does not require that one" too.

**Options:** `pattern` and `message` (required), `unless` (a line matching it is correct), `comment`.
```toml
[rules.colors]
kind = "forbidden-pattern"
files = ["**/*.plm"]
exclude = ["src/View/Theme/Tokens.plm"]
options = { pattern = '#[0-9a-fA-F]{3,8}\b', comment = "//", message = "color outside the tokens" }
```
Faulty (in `src/View/Page/Root.plm`):
```
box { color: #ff0000 }
```
Correct:
```
box { color: line }   // #ff0000 in a comment is ignored
```

## declared-names

**Purpose:** every name a file uses must be declared in the reference files of the rule (`references`, required):
a spring defined in the theme, a translation key. With `declared = false`, a used name must **not** be declared
there (a field reserved by a parent class).

**Options:** `uses` and `declarations` (required; the first group of each match is the name), `message`
(required), `allowed` (names always correct), `declared` (default `true`), `comment` (in the checked files),
`declaration_comment` (in the references).
```toml
[rules.springs]
kind = "declared-names"
files = ["**/*.plm"]
exclude = ["src/View/Theme/Motion.plm"]
references = ["src/View/Theme/Motion.plm"]
options = { uses = '~([A-Za-z0-9_(]+)', declarations = '\bspring +([a-z_]+) +=', allowed = ["0ms"], comment = "//", declaration_comment = "//", message = "unknown spring" }
```
Faulty (`Motion.plm` defines only `spring glide = 300, 30`):
```
prop dp = 0 ~calm
```
Correct:
```
prop dp = 0 ~glide
prop gone = 1 ~0ms
```

## duplicate

**Purpose:** the same text in `minimum_files` files or more: it is to be shared, not copied. Each file holding it
gets a finding, on the first line where it appears. The rule reads all its files as soon as one is in the scope.

**Options:** `pattern` and `message` (required; the first group of `pattern`, or the whole match, is the compared
text), `minimum_files` (default 2), `mask_strings` (quoted texts read as `S` before matching), `comment`.
```toml
[rules.duplicate-local-function]
kind = "duplicate"
files = ["src/**/*.luau"]
options = { pattern = '^local function ([A-Za-z_][A-Za-z0-9_]*)', comment = "--", message = "local function defined in several files" }
```
Faulty (in two files):
```
local function quality() end
```
Correct: the function in one shared module, required by both.

## name-style

**Purpose:** a declared name follows one style. Each segment of a dotted name is judged, except the ones in
`allowed`. When the conversion is sure (`snake_case` to `camelCase`, for example), the message carries the proposed
name; otherwise the name is only reported.

**Options:** `declaration` (required: a regex with one group on the name; with several alternatives, one group each,
and the group that matched is the name), `style` (required: one of `camelCase`,
`PascalCase`, `UPPER_CASE`, or a list of them), `message` (required), `prefixes` (words the name may start with,
followed by at least one more word, such as `is` or `has`), `allowed` (names left alone), `comment`.
```toml
[rules.naming-plm-camel]
kind = "name-style"
files = ["src/**/*.plm"]
options = { declaration = '^\s*let ([A-Za-z_][A-Za-z0-9_]*)\s*=', style = "camelCase", message = "name is not camelCase", comment = "//" }
```
Faulty (proposed name: `sizeOpen`):
```
let size_open = 4
```
Correct:
```
let sizeOpen = 4
```

The engine takes a component whose name starts with a small letter, and it then reads like a keyword of the language. No
rule of its own says so; this one does:
```toml
[rules.naming-component]
kind = "name-style"
files = ["**/*.plm"]
options = { declaration = '^\s*component ([A-Za-z_][A-Za-z0-9_]*)', style = "PascalCase", message = "component without a capital letter", comment = "//" }
```

## abbreviation

**Purpose:** a name is made of whole words. A word from a list of known abbreviations (`btn`, `cfg`, `idx`...) or
from `words` is a finding with its full form; a word shorter than `minimum_length` is a finding without any
proposal (the rule does not guess). Digits are not words. Case is kept in the proposal (`Cfg` gives
`Configuration`).

**Options:** `declaration` and `message` (required), `words` (table: abbreviation, lower case, to full word),
`minimum_length` (default 3), `allowed` (a whole name, a segment or a word), `comment`.
```toml
[rules.abbreviation-plm]
kind = "abbreviation"
files = ["src/**/*.plm"]
options = { declaration = '^\s*let ([A-Za-z_][A-Za-z0-9_]*)\s*=', message = "name holds an abbreviation", allowed = ["x", "y", "id"], comment = "//" }
```
Faulty (proposed name: `buttonRow`):
```
let btnRow = 4
```
Correct:
```
let buttonRow = 4
```

## similar-code

**Purpose:** two blocks of lines that are the same once names and values are erased: a block copied, then its names
changed. The words of the language (`box`, `ellipse`, `row`, `zone`, `fact`, `rule`... in `.plm`) and the names of
fields (so a name written right after `:` too) stay (else all code would look alike); every other name
reads as `I`, a number or a color as `N`, a text as `S`. A block is a finding on its first line, with the other place
(`same shape as src/A.luau:12-27`); of blocks that overlap, only the longest is told, never its pieces. A block in
which more than half of the lines repeat a shape already seen in it is a list (constants, `on press` handlers): it is
data, not a copy, and is left out. The rule reads
all its files as soon as one is in the scope.

**Options:** `minimum_lines` (default 8), `minimum_tokens` (default 50), `comment` (text from it to the end of the
line is ignored), `message` (default `block copied: share it`).
```toml
[rules.similar-code]
kind = "similar-code"
report = true
files = ["src/**/*.luau"]
options = { comment = "--", message = "block copied: share it" }
```
Faulty (in two files, the second with other names):
```
local function area(width, height)
    local total = width * height
    if total > 100 then
        total = 100
    end
    return total
end
```
Correct: the block in one shared function. Exception: `-- pleamar-lint: allow similar-code -- two engines` above the block.

## comment-language

**Purpose:** a comment that is not in English. The rule tells a fault from a doubt.

**Fault** (sure), line by line, on a comment alone on its line, after code, or in a Luau block comment (`--[[ ]]`):
- two different words that only another language uses (function words of French, Spanish and German: `les`, `pour`,
  `der`, `ist`...), or
- letters mostly outside the Latin script (Cyrillic, Japanese, Arabic, Greek...), two at least: `2π` alone is a
  symbol. A symbol or an arrow is no letter, nor is the micro sign.

**Doubt** (to verify, never a fault), on a comment after code or on a block: consecutive lines that hold only a comment
are read together, and the doubt is on the first one. All of these must be true:
- two words at least;
- no common English word. They are a short closed list of the program: articles, prepositions, auxiliaries,
  conjunctions, pronouns;
- no sure fault on the comment;
- a hint, searched only in the words written all in lower case: a word of a second closed list of the program
  (`le`, `dans`, `los`, `della`, `nicht`, `não`, `niet`...) or of the option `words`, the parts around an apostrophe
  included (`d'une`), or a Latin letter that English does not write (`âge`, `l'écran`, `groß`). The English prefix `non-` gives no hint.

The message names the hint: `` `le` is no English word: is this comment in English? ``. So `// le menu` and
`x = 1 -- Ferme le panneau après délai` get a doubt, `// the menu` and `// Zoé Müller` none.

A word with an apostrophe counts once (`l'écran`), a contraction is English (`don't`, `it's`), and the reason of a
`pleamar-lint: allow` does not count.

In every degree these are no words: texts between quotes or backquotes, paths, identifiers, addresses and code.
An accented letter is a hint only: it does not count for the fault (proper names).

**Options:** `comment` (required: the token that starts a comment, for example `//`, `--` or `#`; a `#!` first line is not a
comment), `words` (more words that betray another language, added to the short lists of the program), `message`
(of the fault, default `comment is not in English: translate it`).
```toml
[rules.comment-language]
kind = "comment-language"
report = true
files = ["src/**/*.luau"]
options = { comment = "--", words = ["bouton"] }
```
Fault:
```
-- Bouton pour les réglages
```
Doubt:
```
-- Ferme le panneau après le délai
```
Correct:
```
-- Button of the settings page, by Zoé.
```
Exception: `-- pleamar-lint: allow comment-language -- quoted from the French manual` on the line; for a doubt, on the
first line of the block or the line above it.

**Limits:**
- A comment of one word gets no doubt: only the sure signs find it.
- A comment without a hint stays silent (`fermer menu`).
- A borrowed word written in lower case is a hint (`café`), and a capitalized foreign word is none (`Écran principal`).
- A language that shares words with English (`in`, `is` in Dutch; `a` in Spanish or Italian) stays silent when one of
  them is in the block.

In Luau (`comment = "--"`), the strings are not read, whatever their form (`"..."`, `[[...]]`); the lines inside a
`--[[...]]` comment that do not start with `--` are not read either.

## body-shape-property

**Purpose:** in `.plm`, a property that the engine accepts and ignores on a shape inside a `body`: `opacity`, and
`show` before pleamar 0.9.0-exp.12. A `figure` in a `body` has its `opacity` ignored too. The shape is drawn all the same. A default of every project: it is a trap of
the language, not a convention.

**Options:** `show_is_ignored` (default `false`): `true` when `pleamar --version` is older than 0.9.0-exp.12.
```toml
[rules.body-shape-property]
files = ["**/*.plm"]
```
Faulty:
```
body {
    color: ink
    ellipse { at: 0, 0; radius: 4; opacity: 50% }
}
```
Correct: the property on the `body`, or the shape in a `body` of its own.
```
body {
    color: ink; opacity: 50%
    ellipse { at: 0, 0; radius: 4 }
}
```
Exception: `// pleamar-lint: allow body-shape-property -- kept for a later engine` on the line.

## captured-name

**Purpose:** in `.plm`, a component that is not `strict` reads the names of those that call it before the names of the
scene, and `pleamar --check` says nothing. A finding is a read of `n` in a component that gets the `n` of a caller
while the scene has a `n` too. The caller is a component, or a `repeat` of the scene itself.
**Options:** `caller_first` (default `false`): the order of the engines before pleamar 0.9.0-exp.13.

From pleamar 0.9.0-exp.13, a name read in a component is looked up, the first place that has it answering:
1. its parameters, its `let`s and the variables of its `repeat`s and `for`s;
2. its `prop`s, `pose`s, `fact`s, texts and zones;
3. what its library declares, and what that library imports;
4. only if the library is not `strict`: the callers, in this same order (the facts of their library included), then the scene.

So:
- what the component declares below the read is not there yet, except for `size:`, read after the body;
- the default value of a parameter is read from inside: it sees the parameters written before it and the library;
- a `strict` component never reads its caller: no finding;
- the nearest caller that has the name answers, whatever its kind, and hides those above;
- a name that the scene does not have is what the component asks its caller for: no finding.

With `caller_first = true`, the rule follows the older engines: a finding is a read of `n` when `n` is a `prop` or a
`text` of the component, or a `let`, `prop`, `fact` or `text` written outside every component, and a caller has a `n`
visible at the call: parameter, `let`, `repeat` variable, or `prop` (which only hides the names of the scene). A `let`
of the component hides it only below its declaration (and in `size:`), a default value is read with the names of the
caller, and a `library … strict` protects nothing.

In both orders:
- a word of the language is no read (`fit: cover`, `role: button`); `let t = mix(1, 9, 0.5)` is a number;
- what is given to `children` is read with the names of who wrote it;
- a part (`include`) is read with the names of the place that includes it;
- a number does not capture the read of a colour or of a text, nor the reverse (a text captures a number only when it is
  shown in a text). A parameter without a type is what the calls give it; never called, it can be anything.

The files are read one scene at a time, through `import`, `import … as`, `import "lib:…"` (when the project carries the
library) and `include`: give the rule all the `.plm` files of the project.

Limits: a library that is not among the files is not read; two parts that are each shown `while` something holds are
read as one, so a name of one counts as a name of the other; a `let` written at the top of a part does not count as a
name of the caller.
```toml
[rules.captured-name]
files = ["**/*.plm"]
# An engine before 0.9.0-exp.13:
# options = { caller_first = true }
```
Faulty (`ellipse` reads the `t` of `SunArc`, not the `t` of the scene):
```
let t = 0
component Press() { ellipse { at: 0, 0; radius: t } }
component SunArc(t: number) { Press() }
```
Correct:
```
let pressed = 0
component Press() { ellipse { at: 0, 0; radius: pressed } }
component SunArc(t: number) { Press() }
```
Exception: `// pleamar-lint: allow captured-name -- the caller's value is meant` on the line of the read.

## unsent-event

**Purpose:** the logic listens to an event that the scene never sends to it. `on("x", …)` is only called when the
scene declares `event x ->`; with `event x`, `pleamar --check` says nothing and the function never runs. A finding is
a listener, on its Luau line, whose name is declared `event x` without `->` in a scene file and with `->` in none.

**Doubts** (to verify, never a fault):
- the logic listens to an event that no scene file declares and that the engine does not send by itself: one doubt
  per listener, with the closest declared name when there is one. The engine sends by itself `shown`, `key`,
  `key_down`, `key_up`, `link`, `copy`, `focus`, `blur`, `frame`, `demo`, `microphone`, and the names that start with
  `enter:`, `leave:`, `press:`, `release:`, `scroll:`, `text:`, `submit:`, `paste:`, `drop:`, `fact:`, `model:`,
  `layer:`, `stream:`. An event `html:app` is known when a scene file declares the image `app` as a document that
  runs (`image app = html from page live`), also as `html:Page.doc` for the image of a library and `html:Page.doc@a` for
  the one of the mount `a`;
- the name may be declared by an included file or a library that the rule is not given: one doubt per such file, on
  the line of its `include` or `import`, naming it and the events concerned.

**Options:** `listeners`, the names of the functions and methods that listen (default `["on"]`: `on(…)`, `a.on(…)`,
`a:on(…)`). An empty list or an empty name is an error.

Give the rule all the `.plm` and `.luau` files of the project. The name is a literal (`on("x", f)`, `on "x"`) or a
constant of the file (`local X = "x"`, never reassigned, or `Class.X = "x"` where `Class` is a `local` of the file and
the field is written once).

Limits: a name that is built, or that comes from another module, is not read. Without any scene file, nothing is
asked. The events of all the scene files are
read together: one `event x ->` anywhere makes every listener of `x` silent.
```toml
[rules.unsent-event]
files = ["**/*.plm", "**/*.luau"]
options = { listeners = ["on", "bind"] }
```
Faulty (`event toggle` in the scene):
```
on("toggle", function() mute() end)
```
Correct: `event toggle ->` in the scene, with the same line.
Exception: `-- pleamar-lint: allow unsent-event -- emitted by a plugin` on the line of the listener; for a doubt about an
absent file, `// pleamar-lint: allow unsent-event -- <reason>` on the line of its `import` or `include`.

## undeclared-write

**Purpose:** the logic writes a name that no scene file declares. The write fails only when the line runs, and
`pleamar --check` says so for the logic file of the scene but not for the modules it requires. A finding is `text.x = …`, `fact.x = …`, `model.x = …`, `fact["x"] = …` (also `+=`, `..=`
and the other compound assignments) when no `.plm` declares `x` with `fact`, `model`, `pages`, `hints` or `text x =`.
A `prop` does not count: the engine refuses to write it from the logic. One finding per name and per file, on its first write. A read or a comparison is not a write.
**Options:** `setters`, the functions and methods of the project whose first argument is the written name, such as
`setFact` (empty by default). An empty name is an error.

Give the rule all the `.plm` and `.luau` files of the project. The name is a literal or a constant of the file
(`local X = "x"`, never reassigned, or `Class.X = "x"` where `Class` is a `local` of the file and the field is written
once; a write of that field from another file is not seen). Names of a library are read plain, as `Library.name` and as `Surname.name`
(`import … as Surname`); after the surname of a whole scene (`import scene … as Bar`, `uses scene … as Bar`), any
name of a scene is accepted. A name made in a `repeat` (`fact ws.$i.there`) stands for every name it can make.

**Doubts** (to verify, never a fault):
- the name is built (`"x" .. n`, `` `x{n}` ``, or held by anything other than a constant of the file): one doubt per
  write, citing the expression (`setFact(row.key)`), with the known part of the name and the declared names that match
  it, or that none does;
- a followed name (see below) that nothing declares, when it is joined or found by the name of a field or of a function:
  one doubt where the logic holds the name;
- the name is joined from texts and constants only (`LIST .. ".first"`) and nothing declares it: one doubt per write;
- an included file or a library that may declare the name is not given to the rule: one doubt per such file, on the
  line of its `include` or `import`, naming it and the written names it may declare. No doubt when there is no name
  to explain.

**Followed names.** When the write does not say the name, the rule looks for all the names it may give:
- `for _, name in LIST`, `P.ROWS[n].fact`: the elements of a table written in the file, or once as `Class.NAME = { … }`;
- `channel.fact`: the field `fact` of the tables of the project that have all the fields read from `channel`;
- a parameter (`function P:flip(key) self:setFact(key, …)`): what each call gives, the calls of a function held by a
  field (`{ mark = function(name) … end }`) included; for a function of `setters`, its calls are already judged;
- `for index, one in LIST`, `for index = 1, P.MOST`: the ranks, the keys or the numbers, `index - 1` too;
- `self._name`: all that the project writes in a field of that name, `nil` left out; `a or b` gives `b` when `a` may be
  absent; `string.upper`, `string.lower` and `string.sub` with written bounds are computed.

A name made of several parts is followed one call, or one turn of the loop, at a time: `init(self, "vpn", "vpns")` and
`init(self, "wifi")` never give `vpnSaved`.

When all are known, each is judged where the logic holds it: silent if declared, a fault if not (a doubt in the cases
above). One value that cannot be read, a table changed later (`T[n] = …`, `table.insert`), a field also written as
`x.fact = …`, a function used without being called, `self[…] = …` in the file that reads the field: the write stays a
doubt. A name found through `self`, or joined, is never a fault: at worst a doubt. Another file that writes
`self[name] = …` is not seen.

The rule is silent when:
- the file defines `text`, `fact` or `model` itself (local, parameter, loop variable): none of its `text.x` count;
- the engine makes the name itself: `screen.width`, `pointer.x`, `locale`, `list.pinned`, `items.count`…, and the
  names under `ui`, a `service`, `windows` or `mount`;
- there is no scene file at all.

Limits: a table without one of the fields read is not looked at, and neither is a call such as `self[name](…)`.
The names of all the scene files are read together, so a name declared by another scene is accepted. A
`repeat` name that is only a hole (`fact $name`) accepts any name without a dot.
```toml
[rules.undeclared-write]
files = ["**/*.plm", "**/*.luau"]
options = { setters = ["setFact", "setText"] }
```
Faulty (the scene declares `fact isOpen`):
```
fact.isOpne = true
```
Correct:
```
fact.isOpen = true
```
Exception: `-- pleamar-lint: allow undeclared-write -- made by a plugin` on the line of the write.

## Report mode

Any rule may set `report = true` ([config.md](config.md)). Its findings never change the exit code and are not
listed one by one: one last line counts them all, `pleamar-lint: 42 in report (naming 30, abbreviation 12): --plan`.
They enter neither the baseline nor `LINT_FAILURES`. Exceptions (`allow`) work as for any rule. The faults are
read with `--plan`, which writes a Markdown plan of renames. A rule with the same options and no `report` shows
its faults and exits with code 1. A starting configuration is in [naming.md](naming.md).

## header-comment

**Purpose:** a declaration has a comment just above it, which says what it is. Lines matching `skip` may stand
between the two.

**Options:** `declaration`, `comment` and `message` (required), `skip`, `comment_token` (`"--"` for Luau: the long
strings and block comments are then not code, and a block comment just above the declaration, on one line or
several, is its comment).
```toml
[rules.component-header]
kind = "header-comment"
files = ["src/View/Component/*.plm"]
options = { declaration = '^\s*component ', comment = '^\s*// ', skip = '^\s*(let |$)', message = "component without a comment above it" }
```
Faulty:
```
component Button() { size: 0, 0 }
```
Correct:
```
// Button of a row: its label and its action.
let PAD = 4
component Button() { size: 0, 0 }
```

## same-value

**Purpose:** one value written in several files (a size, a duration, a maximum) must be the same everywhere. The
rule compares several files: as soon as one of them is in the scope, it reads them all.

**Options:** `values` (required, two entries or more: `file`, a file pattern, and `pattern`, whose first group is
the value) and `message` (required). The first value found by the first entry is the one the others must equal; an
entry that finds no value is itself a finding, on the first line of its file. Comments follow the extension of each
file (`//`, `--`, `#`), as exceptions do.
```toml
[rules.bar-height]
kind = "same-value"
files = ["src/View/Component/Surfaces.plm", "menu.plm"]
[rules.bar-height.options]
message = "bar height differs"
values = [
    { file = "src/View/Component/Surfaces.plm", pattern = 'let BAR_H += *([0-9.]+)' },
    { file = "menu.plm", pattern = '^\s*reserve: *([0-9.]+)' },
]
```
Faulty (`let BAR_H = 40` in `Surfaces.plm`):
```
reserve: 42
```
Correct:
```
reserve: 40
```

## unused-name

**Purpose:** a `let`, `fact`, `component` or `event` left in the scene after its last use: neither `pleamar --check`
nor another rule says it. A finding is on the line of the declaration, with the kind and the name.

A name is **cited**, widely, by any word of a scene (expressions, holes of texts, calls, `on`, `emit`, `set`, after
an import surname or a library name as in `menu.Row`), or by any word or quoted text of the logic that holds it. A
comment cites nothing, nor does the key of a property (`size: 4` does not cite `let size`). As the
`no-unused-vars` of ESLint, a name that only cites itself (a `component` that places itself, a `let` in its own
value) is a fault; a `fact` written and never read is left alone, and so are two components that only place
each other. What the engine reads or sends by itself (`screens.count`, `pointer.pressure`, `locale`, `key_down`,
`frame`…) is silent.

**Doubts** (to verify, never a fault):
- the logic builds a name whose known part may give this one (`"w" .. n`, `` `w{n}` ``, `"w%d"`): for `fact` and
  `event` only, the logic cannot reach the others. Texts, constants of the file and `Class.NAME` are known; a
  `fact[a .. b]` with nothing known may be any fact;
- a file cited by `import`, `include`, `uses` or `mount` is not among the files of the rule and may use the name
  (not the libraries of the engine, `pleamar:ui`): one doubt per such file, on the line that cites it, with the
  number of names and the first ones;
- the declaration is in a `library` that no file of the rule imports or mounts: another project may; one doubt per
  such file, with the number of names and the first ones.

**Options:** `kinds`, the kinds judged (default `["let", "fact", "component", "event"]`). An empty list or an
unknown kind is an error.

Give the rule all the `.plm` and `.luau` files of the project, **tests included**: a test may be the only one that
cites a name. A name that is only used from outside (a shell script that sends it with `--say`) is not seen.

```toml
[rules.unused-name]
files = ["**/*.plm", "**/*.luau"]
```
Faulty:
```
let gap = 8
ellipse { at: 0, 0; radius: 10 }
```
Correct: `ellipse { at: 0, 0; radius: gap }`.
Exception: `// pleamar-lint: allow unused-name -- set by a script` on the line of the declaration.

## redrawn-shape

**Purpose:** a shape that a component already declares to be, written again, does not follow when the component
changes. The original of a shape is the component whose **`size:`** has its measures, not one that merely draws a
small shape like it. The **face** of a component is that size, compared by **value** (`2 * H` is `40` when `H = 20`,
`let`s followed), and the corner that covers it, taken in this order: from a shape of the component at that size;
from a zone at that size; from a component it calls with exactly these measures as arguments (parameters replaced by
the arguments or the default values, a few calls followed). Else the corner is unknown. Every component a scene
reaches is compared, whatever its role (one caller is enough). A fill and a border one above the other are one
finding; a ring (`stroke`) and a filled shape are not the same shape. An `ellipse` of radius `r`, shape or zone,
covers `2r, 2r` with a corner of `r`: a `34, 34` box with `corner: 17` and an ellipse of radius 17 are one shape.
An ellipse with a `scale:` is not compared, unless it is written as numbers worth 1 (a `let` worth 1 does not count).
An `image` is never compared and gives no corner nor fill to a face: what it holds makes it, not its size.
Each scene is judged by itself; a place that several scenes reach is told once, a fault before a doubt.

- A **fault** when one component has this face with sure measures and the same corner, and a measure of both sizes
  is written with the same `let` (the same declaration, through `import`, not only the same word); it names the
  component, its file and line.
- A **doubt** when several components have it, when its measures are only known by the default value of a parameter
  (`w: number = WIDE`), when its corner is unknown, when the shape is in a component that declares the same size,
  or when the values are equal without a common `let` (`same numbers as …`).
- Never judged: the shapes of the only component that declares that size, a component with a measure that cannot be
  worked out, scenes that share no file, a generated file, and a shape **without a corner whose measures are bare
  numbers** (`10, 10`, a `1` px line): such numbers say nothing about where the shape comes from. A rounded corner,
  or a measure written with a name (a `let`, one of a component included), is compared. The name is read on the
  shape itself: a zone at the same place does not make bare numbers comparable.
- **Option** `ask_unsure` (default `true`): `false` leaves out what rests on numbers alone. A component whose corner is
  unknown is then no original, unless it writes the same shape itself, and `same numbers as …` is not asked. It
  makes no fault: when such a component stands beside one sure original, the question between the two stays.

```toml
[rules.redrawn-shape]
files = ["**/*.plm"]
```
Faulty (`H` is a `let` of the file, `Chip` declares `size: 40, H` and draws a box of that size with `corner: 4`):
```
box { from: 5, 5; size: 40, H; corner: 4 }
```
Correct: `Chip()`. When `Chip` is in a folder above, a first `option:` line says to move it down before calling it; the
last one is the exception to write.
Exception: `// pleamar-lint: allow redrawn-shape -- a shadow of the chip` on the line, or just above.

## redrawn-motion

**Purpose:** one animation written twice or more in the files of a scene: a `prop`, its `follow` and its reset at
once (`~0ms`), with the same spring and values; the names of parameters, turns and state are set apart. The members
of one group (`lag.x`, `lag.y`) declared in one block are one animation, in whatever order they are written. Two
different animations of one line are judged apart. Each scene is judged by itself.

- One generic or shared component carries it: every other place is a **fault** that names it, the second one inside
  that component too.
- No component carries it: every place is a **fault** that cites the others; make it a shared effect.
- Several components carry it in one scene: a **doubt** at every place.

Generated files are not read, and two scenes that share no file are counted apart.

```toml
[rules.redrawn-motion]
files = ["**/*.plm"]
```
Faulty, in two components:
```
prop fade = 0 ~quick
follow fade = if(isOn, 1, 0)
on change isOn while not isOn { fade: 0 ~0ms }
```
Correct: one shared component that does it, called by both. The `option:` lines are those of `redrawn-shape`.
Exception: `// pleamar-lint: allow redrawn-motion -- two on purpose` on the line of the `prop`, or just above.

## layer-call

**Purpose:** a project sorts its components by stages (tokens, bricks, pages…). A call that goes up, from a low stage to
a high one, breaks that order: the brick can no longer be used alone. The order is the one [written](#a-written-order)
in the configuration; for a folder without one, it is the way most calls go.

- For a call from a file to a unit of another file, their deepest common folder is taken; the two stages are its direct
  subfolders that lead to each file (`src/View/Page/x.plm` to `src/View/Widget/Links/y.plm`: `src/View/Page` and
  `src/View/Widget`). Not counted: a file directly in the common folder, a test, example or prototype, a generated file,
  a call that is ambiguous or not resolved, a call by `mount`.
- Links are counted, one caller and one called component, not repetitions. A direction is clear when at most one link
  in **five** goes the other way.
- A clear pair: each call against it is a **fault**, with both counts. A shared pair: **one doubt**, on the first call of
  the rarer direction (at equal counts, the first in the order of the paths).
- A circle of three stages or more, each pair being clear: one **doubt** on the first call of its weakest step, which
  cites the circle. Among the circles that share their weakest step, for each folder that is on one, a short one
  through it is told (a shortest way to it, then from it back), each circle once; a circle that a shorter call cuts
  across is said by the shorter one. Where folders are many and intertwined, a folder whose only circle goes a longer
  way round may not be named.
- A stage that calls over the one between (`A` calls `C`, while `A` calls `B` and `B` calls `C`): one **doubt** per pair,
  unless `C` is a tool, that is, called by two stages or more besides `A`. It is judged only when the three pairs have a
  clear direction.
- A project without two stages that call each other has no finding.

`--structure` tells the order, deduced or written, and proposes the one to write ([structure](structure.md#layers)).

### A written order

An order that the project has approved is written with the option `orders`, one entry per common folder:

```toml
[rules.layer-call]
files = ["**/*.plm"]

[[rules.layer-call.options.orders]]
folder = "src/View"                                             # "" for the root
stages = ["Theme", "Component", "Widget", ["Layout", "Page"]]   # from the bottom up; a list is one rank
planned = ["Widget"]                                            # optional: stages that are not made yet
```

In that folder the written order replaces the deduction: no majority, no circle, no call over a stage.

- A call to a **higher rank**, or to another stage of the **same rank**, is a **fault** on each line, however many
  calls go that way. A call to any lower rank is allowed.
- A stage that takes part in a call and has no place in the order: one **fault**, on the line of the folder in the
  configuration, with its first call. None of its calls is judged until it has a place, so no exception and no baseline
  silences it.
- A folder or a stage that holds no `.plm` nor `.luau` file (renamed, mistyped) is a **fault** on its line of the
  configuration, unless it is in `planned`; a stage in `planned` that is made is one too, until it is removed from
  there. They are told by every check, even of a few files; no exception and no baseline silences them.
- When `files` also takes the `.luau` files, their `require` count like calls, between the folders of a written order
  only.
- From **three** exceptions between the same two stages, whichever way their calls go, one question on the line of the
  stage in the configuration, with each place and its reason: is the written order still the right one? It is asked by
  `--all` and `--structure`, fails no run, and no exception hides it. The order is never changed by the linter. The option
  `max_exceptions` (a whole number, 1 or more; default 3) sets from how many.
- Refused, with exit code 2: fewer than two ranks, an empty rank, a stage named twice or holding a `/`, a planned stage
  that is not in `stages`, two orders for one folder, a `folder` that is not written from the root of the project (`./v`,
  `/v`, `v/`, `v/../w`), a `max_exceptions` of 0.

### The ways out of a call up

Under a fault of this rule between two `.plm`, `option:` lines tell what can be done, from what the files show:

- **move** the called component down to the file of its caller, with the `import` to add: only when all that it uses is
  seen from there, no name is taken, and it writes no path;
- **call** it where the caller is called, higher up, not in the caller: only when a stage high enough does call it, and
  when neither the called component nor what it calls reads a name that its caller gives it. What the text does not show (the place on screen, what the caller passes) is said as `not checked`;
- **keep** it: the exception to write above the call, without its reason, which is yours to give. Always the last.

A way that cannot be is not told. They change neither the message, nor the baseline, nor the exit code.

```toml
[rules.layer-call]
files = ["**/*.plm"]
```
Faulty, when `View/Widget` calls `View/Component` almost always:
```
component Chip() { Menu() }   // View/Component/chip.plm calls View/Widget/menu.plm
```
Correct: the call is in the widget, which gives the component what it needs.
Exception: `// pleamar-lint: allow layer-call -- the tooltip is a widget` on the line, or just above.

## file-dependency

**Purpose:** a file says itself what it needs, and what it needs exists, serves, and does not need it back. The rule
reads the `.plm` and the `.luau` files together; it has no option.

- **A `require` that finds no file** is a **fault**. The engine looks for a module from the folder of the logic that a
  scene or a library starts (`app/s.luau` for `app/s.plm`), whatever the file that asks for it; one of these folders is
  enough. A name that the engine refuses (`./b`, `../b`, `b.luau`) is one too, even when that file exists. Not judged:
  a path that is computed (`require("page/" .. name)`), a file that no scene reaches, a `require` under `pcall` or
  `xpcall`.
- **Luau files that require each other in a circle**: one **fault** per circle, on its first `require` in the order of
  the paths; the message gives the round. A `require` inside a function makes no circle, since both files are read whole
  when it runs, unless the file runs this function itself while it is read: written in place (`(function() … end)()`),
  given to `pcall`, or a local function that it calls by its name.
- **An `import` that serves no scene** is a **fault**: no name of the library, nor of what it alone brings, is read in
  the scenes that reach this import. Not judged: a library that does something without being named (a fact, a text, an
  event, a font, translations, a logic `.luau` beside it), a file that no scene reaches, a scene with a file that is
  missing.
- **Folders that depend on each other**, by `require` or by `import`, in twos or in a longer circle: one **doubt** per
  circle. Nothing is asked when a circle of files says it already, nor when [`layer-call`](#layer-call) asks about
  the same folders; tests, examples and generated files do not count.
- **A Luau file that nothing loads**: one **doubt**. The engine starts the logic that bears the name of its scene or of its
  library (`s.luau` beside `s.plm`), then what it requires, and says nothing of the others. Nothing is asked in a project
  without a scene, nor where a `require` has a path that is computed, nor in a folder at the top of the project, such as
  `tools/`, that holds no scene file and nothing that is loaded; tests, examples, generated files and
  `*.d.luau` do not count.
- **An image whose file is not there**: one **doubt**, on `image x = file "..."`, on `lens = image "..."` and on the text
  of an `html from`. The engine compiles the scene and shows nothing. Not judged: a full path, a path in `~`, a path that
  leaves the project, `pixels "..."`, a file named by the logic (`sound.play`).

Left to others: an `import` or an `include` that finds no file or goes in a circle (the engine refuses it), a
`require` that is never used ([`luau-types`](#luau-types)).

A module that exists without being read (a symbolic link, a file left out by `files` or `exclude`, or that git ignores)
is found, but what it requires itself is not known; the result is then never cached.

```toml
[rules.file-dependency]
files = ["**/*.plm", "**/*.luau"]
```
Faulty: `Clock.luau` requires `Alarm.luau`, which requires `Clock.luau`.
Correct: what both need goes to a third module, which requires neither.
Exception: `-- pleamar-lint: allow file-dependency -- written by the build` on the line, or just above.

## injected-command

**Purpose** (`.luau` and `.plm`): a script given to an interpreter holds no value from outside (CWE-77). The interpreter
runs whatever the value contains: a file named `$(rm -r ~)` is enough. Read: `-c` of `sh`, `bash`, `dash`, `zsh`, `fish`,
`python` and `python3`, `-e` of `node`, `perl` and `lua`, wherever it is in the list of arguments, and the `launch "..."`
of a scene, which the engine gives to `sh -c`.

| Where the value comes from | Answer |
|---|---|
| a written text, a number, `tonumber(...)`, `#list`, a calculation, a choice between written texts, a loop over a written list of texts, a parameter that every call gives as a written text | nothing |
| any other parameter, a field, what the logic receives from outside | **fault** |
| the result of another function, which may protect it | **doubt** |
| what cannot be read; a whole script or list of arguments that comes from a variable, or a list that is changed after it is written | **doubt** |

**Options:** `runners`: the names of the functions or methods that start a program (default `["run", "spawn"]`). Add those
of the project, or what they start is not checked: `options = { runners = ["run", "spawn", "start"] }`.

Faulty:
```luau
run("sh", { "-c", "cat " .. path })
```
Correct: the value is an argument after the script, and is only data.
```luau
run("sh", { "-c", 'cat "$1"', "sh", path })
```
Not seen: a program named by a variable (`run(command, arguments)`), an interpreter started by another program (`env`,
`setsid`, `sudo`). A value in the arguments of a program that is no interpreter is no fault, and `apps.launch` neither:
the engine only accepts the exact command of an installed application.
Exception: `-- pleamar-lint: allow injected-command -- the name was checked above` on the line, or just above.

## unsafe-script

**Purpose:** a script does not let others act on the machine. The rule reads the shell scripts (by their extension or
their `#!` line), the scripts that the logic gives to a shell, the programs it starts itself (`run("curl", { ... })`) and
the `launch "..."` of the scenes.

- **A download run as it comes** is a **fault** (CWE-494): `curl ... | sh`, `sh -c "$(curl ...)"`.
- **A download that accepts any certificate** is a **fault** (CWE-295): `curl -k`, `wget --no-check-certificate`.
- **A file that everyone may write** is a **fault** (CWE-732): `chmod 777`, `chmod o+w`, `chmod a+w`. Not with the sticky
  bit (`1777`), nor for `+w` alone, which the system limits.
- **What is typed in a secret field, given as an argument** is a **doubt** (CWE-214): `run("sudo", { "-v", text.pw })` with
  `input pw { secret: true }`. Any program of the machine can read the arguments of another: `{ input = text.pw .. "\n" }`
  gives it on the input instead. The fields are those of the scenes that the rule reads.
- **An address in `http://`** is a **doubt** (CWE-319), unless it is the machine itself (`localhost`, `127.0.0.1`).

The program that `find` starts (`-exec`, `-execdir`, `-ok`, `-okdir`) is read too. A line whose place in the script is
not sure (a quote never closed, commands held in each other more than 32 deep) gives a doubt instead of a fault. Comments, texts that are only shown
(`echo`) and here-documents say nothing.

**Options:** `runners`, as for [`injected-command`](#injected-command).

Faulty:
```
curl -s https://example.org/install.sh | sh
```
Correct:
```
curl -so install.sh https://example.org/install.sh
echo "$EXPECTED_SUM  install.sh" | sha256sum --check && sh install.sh
```
Not seen: a download run by a later command without a check, a predictable name in `/tmp`. Quotes are left to
[`shell-check`](#shell-check).
Exception: `# pleamar-lint: allow unsafe-script -- the server of the house has no certificate` on the line, or just above.

## written-secret

**Purpose:** no password, token or key is written in the project (CWE-798): whoever reads it has it, and its history
keeps it. Any text file can be given to the rule; comments are read too.

- **A whole known key** is a **fault**: a private key (PEM), a token of GitHub (`ghp_`, `github_pat_`), GitLab (`glpat-`)
  or Slack (`xoxb-`, `xoxp-`), a key of AWS (`AKIA`, `ASIA`), Anthropic (`sk-ant-`), OpenAI (`sk-proj-`), Google (`AIza`)
  or Stripe (`sk_live_`). The length and the characters count: a start alone, or a made-up key (`ghp_xxxx`, a row such as
  `ABCDEF`, the end `EXAMPLE`) is none.
- **A name that says a secret** (`password`, `token`, `apiKey`...) and receives a text of 12 characters or more, without
  space, that mixes letters and digits, is a **doubt**. A text with a part to fill in (`$NAME`, `{name}`, `<name>`,
  `name(x)`) is none.

The secret is not repeated in a finding, in the cache nor in the baseline: a finding holds the kind of the key with its
fingerprint, or the name that receives the text. The findings of the other rules and `--structure` show `<GitHub token>` or
``<text of `password`>`` instead, also where they cut it; only the last line of a private key, when it is shorter than 12
characters, can be quoted. The rule has no option.

Faulty: `local API_TOKEN = "..."` with a real token.
Correct: the token is read from a file out of the project, and the one that was written is revoked: removing the line
is not enough.
Not seen: a key cut in pieces, a key of another service under a name that says nothing.
Exception: `-- pleamar-lint: allow written-secret -- a key of the tests` on the line, or just above.

## missing-permission

**Purpose** (`.plm` and `.luau` together): what the logic uses must be allowed by the `permissions` of its scene. The
scene compiles without it, `pleamar --check` says nothing: the engine refuses the call while the scene runs.

A **fault**, at the line of the call, when the code writes the name and no permission allows it:

- a program of `run`, `spawn` or `stream.spawn`, and the words after it when `run:` names some: `run: "git status"` does
  not allow `git push`;
- a service: listening (`sys.watch`, `sys.ask`, `service … as …`) is allowed by `"audio"`, commanding (`sys.call`) by
  `"audio.volume"` or `"audio.*"`. The functions that use a service are counted: `sound.play`, `pad.on`, `canvas.save`…;
- another scene, `sys.call("say", "bar", …)`: `services: "say:bar"`;
- another machine, `stream.open(…, { connect = … })`: `hosts: "cam.local:8080"`. This machine needs none;
- a variable given to a program when it decides which code runs (`PATH`, `LD_PRELOAD`…): `env: "PATH"`.

A **doubt**:

- what is allowed too widely (CWE-250): an interpreter alone (`run: "sh"`), every scene (`"say:*"`), a variable that
  decides which code runs;
- a service that an imported library listens to and that its scene does not allow;
- a call written under `pcall` or `xpcall`, even in a function that runs later: the logic may only ask whether it is
  allowed;
- what the code does not write whole: an argument with a computed value, an `include` that is not found, a logic shared
  with a scene that does allow it.

Not seen: a name that is computed, a program that only a script of `sh -c` starts (the engine checks `sh` alone). What
the project defines under a name of the engine (`local function run`) is not a call of the engine. The names are those
of pleamar 0.9.0-exp.17. The rule has no option.

```toml
[rules.missing-permission]
files = ["**/*.plm", "**/*.luau"]
```
Faulty: `permissions { run: "date" }` with a logic that calls `run("grim")`.
Correct: `permissions { run: "date", "grim" }`.
Exception: `-- pleamar-lint: allow missing-permission -- only called by the other scene` on the line, or just above.

## refused-argument

**Purpose** (`.plm` and `.luau` together): what the logic gives to a function of the engine must be something that it
takes. The scene compiles and `pleamar --check` says nothing: the engine refuses the call while the scene runs, whatever
the permissions.

A **fault**, at the line of the call, when the code writes the value:

- a file outside the folder that the function reads: `sys.ask("files.read", "../secret.txt")`, `sound.play("../coin.wav")`,
  `stream.open(…, { file = "/etc/film.mjpeg" })`, `require("../shared")`, `canvas.save(…, "../art.png")`;
- a recording that is not a `.wav`: `microphone.record("notes.mp3")`;
- what a loudspeaker plays, opened as a microphone: a `device` that ends with `.monitor`;
- several commands in one: `sys.call("say", "bar", "emit a\nemit b")`;
- an address instead of a file of this machine: `video.open`, `image pic = file "https://…"`;
- a function, or a table inside six others, sent with an event: it becomes `nil`.

A **doubt**:

- an event sent without all that its declaration carries: `event moved(x, y)` and `emit("moved", { x = 1 })`. The engine
  sends it and says nothing;
- a sound whose name ends with `.mp3`, `.flac`…: the engine reads what the file holds, WAV or Ogg Vorbis only.

Not seen: a value that is computed, a file that does not exist, the bounds of `rate`, `channels` and of the format of a
camera. What the project defines under a name of the engine is not a call of the engine. The refusals are those of pleamar
0.9.0-exp.17. The rule has no option.

```toml
[rules.refused-argument]
files = ["**/*.plm", "**/*.luau"]
```
Faulty: `sys.ask("files.read", "../notes.json", "json")`.
Correct: `sys.ask("files.read", "notes.json", "json")`.
Exception: `-- pleamar-lint: allow refused-argument -- the project's own test of the refusal` on the line, or just above.

## unknown-name

**Purpose** (`.plm` and `.luau` together): a name must be the one of something. The engine takes a key, a zone, a field or
an action that does not exist without a word, `pleamar --check` too, and nothing ever happens.

A **fault**, with the name to write:

- a key that no keyboard gives: `on key Escap`, `on key Space` (`space`), `on key Page_Up` (the engine says `Prior`, and
  `Next` for `Page_Down`), `on key ctrl+z` (`Ctrl+z`), a multimedia key without what the engine puts before it
  (`XF86AudioPlay` for `XF86XK_AudioPlay`);
- Shift alone with a key that writes a character: `on key Shift+question` is `on key question`, `Shift+a` is `A`;
- in `held(…)`, an upper case letter or a modifier: `held("A")` is `held("a")`.

A **doubt**, with the closest name:

- `on("press:…")`, `release:`, `enter:`, `leave:`, `scroll:`, `drop:` for a zone or a shape that no scene file has;
- `focus("…")`, `on("text:…")`, `submit:`, `paste:` for a field that no scene file has;
- a service that `sys.watch` does not follow, an action that `sys.call` and `sys.ask` do not have, an option that
  `sound.tone`, `stream.open` or an image in a text (`![a](b){size=2}`) does not read, a state that the microphone never
  has;
- a field of a `model` that a service does not give, or that a row of the logic writes otherwise, when it is one of the
  known fields but for a letter or two.

Not seen: a name that is computed, one that a file not given to the rule may declare, `play("…")` and `on("layer:…")`,
`Ctrl+Shift+z` and `Shift+Tab`, which depend on the keyboard. A service or a field that the scene itself writes wrong is
an error of the engine. The names are those of pleamar 0.9.0-exp.17: with a newer engine, `allow` one that it adds. The
rule has no option.

```toml
[rules.unknown-name]
files = ["**/*.plm", "**/*.luau"]
```
Faulty: `on key Page_Up { page -= 1 }`.
Correct: `on key Prior { page -= 1 }`.
Exception: `// pleamar-lint: allow unknown-name -- the key that our own keyboard sends` on the line, or just above.

## idle-property

**Purpose** (`.plm`): a property must do something where it is written. The engine reads it, `pleamar --check` says
nothing, and what was asked for is never seen.

| Property | Has no effect |
|---|---|
| `blend` | on a shape that is not in a `body`: a shape melts only into the others of its `body` |
| `glass` | on a shape inside a `body`: the `body` says it for all of them |
| `frost` | with `lens: false`: the compositor blurs, and nothing says how much |
| `steps` | without a `corner:`, whose rounding it draws as a staircase (`box`, `row`, `column`, `shader`) |
| `tight` | on a text without a `width:`, or with `align: center` or `right` |
| `link`, `code`, `quote`, `heading`, `strike` | on a text without `markdown: true` |
| `carry_icon` | without `carries:` |
| `anchor`, `margin`, `level`, `reserve` | on a surface with `kind: window`, which the compositor places |

Not judged: a value that is computed (`lens: is_bent`) or that turns the property off (`blend: 0`, `tight: false`), what is
given to a component, and `blend` right inside a component, which may be called in a `body`. `opacity` and `show` on a
shape of a `body` are those of [`body-shape-property`](#body-shape-property). Each line was read in the code of pleamar
0.9.0-exp.17: with a newer engine that uses one of them, `allow` it. The rule has no option.

```toml
[rules.idle-property]
files = ["**/*.plm"]
```
Faulty: `text "{message}" { at: 0, 0; tight: true }`.
Correct: `text "{message}" { at: 0, 0; width: 240; tight: true }`.
Exception: `// pleamar-lint: allow idle-property -- the width comes with the next version` on the line, or just above.

## accessible-control

**Purpose** (`.plm`): what a person presses, turns or fills must be told to a person who cannot see it, and to an agent.
`pleamar --check` says nothing: the engine names in its log the zones that say nothing, once it is asked for them.

| Asked about | When |
|---|---|
| a zone or a shape that can be pressed | it has no `label:`, and no word is written where it is |
| an `input` | neither `label:` nor `placeholder:` |
| `role: toggle`, `role: tab` | without `checked:`, without `selected:`: the state is never told |
| `role: slider` | no `on drag` nor `on scroll` listens to it: a screen reader cannot turn it up or down |
| `value:` of a slider | written as a text: it is read as words, not as the number of a slider |

It is always a question: whether a word falls in a zone is only known once it is drawn. A zone is asked about when what is
drawn beside it, in the same group or the same component, writes no word and calls no component that may write one. A zone
drawn apart from what it covers, in a `part` or in a `repeat` without a size, is left alone. Never asked about: what is
`agent: hidden`, and the files with a surface that locks the session or that is kept out of captures or from agents. The
rule has no option.

```toml
[rules.accessible-control]
files = ["**/*.plm"]
```
Asked about: `zone box mute { from: 0, 0; size: 24, 24; cursor: pointer }` beside an `image`.
Correct: `zone box mute { from: 0, 0; size: 24, 24; cursor: pointer; label: "Mute" }`.
Exception: `// pleamar-lint: allow accessible-control -- only a preview, nothing to press` on the line, or just above.

## missing-keyboard

**Purpose** (`.plm`, `.luau`): a surface that says no `keyboard:` asks for none. The keys that its scene waits for then go
to another window, and the engine says nothing of it.

Asked about, once for a scene, at its first place that waits for keys: `on key`, `on keyup`, `hints`, and `on("key", …)`,
`on("key_down", …)`, `on("key_up", …)` in its logic. The files that it includes and the modules of its logic are followed.

Never asked about: a scene with one surface that asks for the keyboard, that is a window (`kind: window`) or that locks the
session (`kind: lock`); one with a `popup` that has `keyboard: true`, or with `windows`; a part or a library alone; a scene
that another one shows; a scene that includes a file not found. An `input` alone is not asked about: another program may hand
over what is typed. The rule has no option.

```toml
[rules.missing-keyboard]
files = ["**/*.plm", "**/*.luau"]
```
Asked about: `surface { size: 300, 200; anchor: top }` with `on key Escape { open = false }`.
Correct: `surface { size: 300, 200; anchor: top; keyboard: on_demand }`, or `keyboard: exclusive while open`.
Exception: `// pleamar-lint: allow missing-keyboard -- the shell hands the keys over` on the line, or just above.

## unguarded-control

**Purpose** (`.plm` and `.luau` together): a sensitive place of a scene has the precaution that the documentation of
pleamar asks for. The engine says nothing when it is missing, and it may be wanted: the rule only asks (**doubts**).

- **A password that is shown** (CWE-549): an `input` without `secret:`, whose name ends with `password`, `passphrase`,
  `passcode`, `pwd`…, or whose `placeholder` or `label` says password, passphrase, passcode or PIN. `agent: no` does not
  hide it; `agent: hidden` does.
- **A screen that locks and never opens again**: a surface `kind: lock` with `open: locked`, when no scene and no logic
  writes anything but `true` in `locked`.
- **An answer that only a person should give**: the field whose text goes to `sys.call("polkit.answer", …)`, the button that
  sends it, and a control whose `label` deletes everything or pays, without `agent: no`.
- **An answer to a pairing that names no question**: `sys.call("bluetooth.confirm")` without the `pairing_id`.

Not seen: a `label` or a `placeholder` in another language than English, or given by a parameter; an answer sent by a
function of the project; a lock whose `open:` is more than one name. What the documentation asks is that of pleamar
0.9.0-exp.17. The rule has no option.

```toml
[rules.unguarded-control]
files = ["**/*.plm", "**/*.luau"]
```
Faulty: `input answer { at: 9, 9; placeholder: "Password" }`.
Correct: `input answer { at: 9, 9; placeholder: "Password"; secret: true; agent: no }`.
Exception: `// pleamar-lint: allow unguarded-control -- the code is read aloud by the device` on the line, or just above.

## unused-permission

**Purpose** (`.plm` and `.luau` together): a scene is allowed only what it uses (CWE-250). The rule only asks: one
**doubt** by `permissions` block, which names every `run`, `services` and `env` that nothing seems to use.

- `run` is used when a text of the logic is the program or a command that starts with it; `run: "node tools/usage.js"` is
  looked for as `node`.
- `services` is used when a text or a name of the logic gives the service (`"audio.volume"`, `sound.play`), or when the
  scene has its `service`, `camera.on` or `screen.on`. `canvas` uses `files`.
- `env` is used when the logic names the variable.

The logic is the `.luau` beside the scene with what it requires; all of the project when a `require` has a computed name.
A file brought by `include` shares the permissions of its scene, a library has its own. When a name is computed, or when
a file could not be read, the question says so.

A program that only a script of `sh -c` starts needs no permission: the engine checks `sh` alone. The `hosts` are not
checked. What is used without being allowed is for [`missing-permission`](#missing-permission). The rule has no option.

```toml
[rules.unused-permission]
files = ["**/*.plm", "**/*.luau"]
```
Faulty: `permissions { run: "date", "grim" }` with a logic that only runs `date`.
Correct: `permissions { run: "date" }`.
Exception: `// pleamar-lint: allow unused-permission -- asked by a plugin` on the line, or just above.
