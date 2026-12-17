# Rules

Every rule reads only the files given by its `files` setting ([config.md](config.md)). A finding is one line:
`file:line: rule: message`.

## Exceptions

`pleamar-lint: allow <rule> -- <reason>` in a comment of the faulty line, or of the line just above
(`//` in `.plm`, `--` in `.luau`, `#` in `.sh`). The reason is required. A marker without a reason, or naming an
unknown rule, is itself a finding of the rule `exception`.

```
grid { columns: 8 }   // pleamar-lint: allow literal-outside-let -- the language wants a literal
```

## whitespace

**Purpose:** no tab character and no trailing space on any line. **Options:** none.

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
percentage, is a finding unless the line starts with `let` or `spring`. Durations (`250ms`) are allowed anywhere;
quoted text and `//` comments are ignored. A number glued to a letter, a digit, `_`, `.` or (before it) `#` is not
a number (`w2`, `1.2.3`, `#202020`).

**Options:** `allowed`: numbers allowed anywhere, written as in the source (default: none).
```toml
[rules.literal-outside-let.options]
allowed = ["0", "1", "2", "0.5"]
```
Faulty:
```
box { width: 12; height: 50% }
```
Correct:
```
let card_width = 12
spring soft = 300, 20
box { width: card_width; x: 0; duration: 250ms }
```

## luau-global

**Purpose** (`.luau`): no global variable. At the top level of a line (no indentation), an assignment to a bare
name (`count = 1`), a global function (`function run(`), or any use of `_G`, is a finding. Text after `--` is a
comment and is ignored. **Options:** none.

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
