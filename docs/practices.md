# Practices

The norms and good practices behind the linter, each recorded once, in
[`src/model/practices.rs`](../src/model/practices.rs). The part under "Catalogue" tells that file; a test keeps both
alike. The words are ours: the sources are cited, not copied.

- Following these practices does not make a project conform or certified, and neither does the linter.
- The text of the ISO standards is sold and was not read: only their public contents and definitions.
- "Checked by" names what looks after a practice today, maybe only in part: a rule runs when the configuration turns it
  on, an answer of [`--structure`](structure.md) only tells. `no-cycle` is checked on folders; a circle of imports
  between files is refused by `pleamar --check`, not by the linter. `declared-imports` is only checked for what is not
  found. The security practices are only checked for what a text shows: the linter is no audit tool.
  `peers-apart` is only checked when two folders call each other: a call one way between peers is not seen.
- Nothing checks these yet: `generic-to-specific`.

## Catalogue

### `written-once`

A drawing, an animation or a piece of code is written once.

Why: A copy does not follow when the original changes.

- international standard: [ISO/IEC 5055:2021](https://cwe.mitre.org/data/definitions/1041.html), CWE-1041.

Checked by: rule `duplicate`; rule `similar-code`; rule `redrawn-shape`; rule `redrawn-motion`; `--structure`: repeated drawings, animations and sequences of calls.

### `named-values`

A colour, a size or a duration that is repeated has a name, given in one place.

Why: The value then changes everywhere by changing it there.

- public specification: [Design Tokens Format Module 2025.10](https://www.designtokens.org/TR/2025.10/format/), the format of design tokens. Report of a community group: neither a W3C standard nor on the way to being one.
- international standard: [ISO/IEC 5055:2021](https://cwe.mitre.org/data/definitions/1052.html), CWE-1052. Meaning extended here: The weakness is about a literal that initialises data; we apply it to any repeated value.

Checked by: rule `literal-outside-let`; rule `same-value`; `--structure`: common colours, durations and text sizes.

### `separate-parts`

Pieces are kept apart, so that each can be reused and changed on its own.

Why: A change then stays within the piece it is about.

- international standard: [ISO/IEC 25010:2023](https://www.iso.org/), maintainability.

Checked by: `--structure`: assembled pieces and long files holding several pages.

### `generic-to-specific`

The stages go from the most generic to the most specific: values, components, assembled pieces, pages.

Why: One knows where to look for a piece and where to put a new one.

- common practice: [Atomic Design](https://atomicdesign.bradfrost.com/chapter-2/), chapter 2. Meaning extended here: Our stages are not the stages of the source.
- common practice: [Feature-Sliced Design](https://feature-sliced.design/docs/reference/layers), Layers. Meaning extended here: Our stages are not the layers of the source.

Checked by: nothing yet.

### `calls-go-down`

A folder only calls stages more generic than its own.

Why: A generic piece that depends on a specific one can no longer be reused without it.

- common practice: [Feature-Sliced Design](https://feature-sliced.design/docs/reference/layers), the import rule on layers.
- international standard: [ISO/IEC 5055:2021](https://cwe.mitre.org/data/definitions/1054.html), CWE-1054. Meaning extended here: The weakness is about a call that skips a layer other than a common utility one; we also ask for the direction.

Checked by: rule `layer-call`.

### `peers-apart`

Two folders of the same rank do not call each other; what they share goes down.

Why: Each of them can then change or leave without the other.

- common practice: [Feature-Sliced Design](https://feature-sliced.design/docs/reference/layers), the import rule on layers.

Checked by: rule `layer-call`.

### `no-cycle`

Neither folders nor files call each other in a circle.

Why: No piece of a circle can be understood or changed alone.

- international standard: [ISO/IEC 5055:2021](https://cwe.mitre.org/data/definitions/1047.html), CWE-1047.

Checked by: rule `layer-call`; rule `file-dependency`.

### `declared-imports`

A file imports itself what it uses, with nothing that is missing or unused.

Why: What a file depends on is then read in the file itself.

- pleamar language: [pleamar language reference](https://github.com/k4ditano/pleamar/blob/main/docs/11-language-reference.md), `import`. The engine refuses a path that leads to no file, imports in a circle, and a `strict` library that reads a name of the scene; the rest of the practice is usage.
- common practice: [ESLint](https://eslint.org/docs/latest/rules/no-unused-vars), `no-unused-vars`. Meaning extended here: The source is about variables of JavaScript; we apply it to imports.

Checked by: `--structure`: unresolved calls and missing files; rule `file-dependency`.

### `no-dead-part`

There is no piece that nothing calls.

Why: A dead piece is read and maintained for nothing.

- international standard: [ISO/IEC 5055:2021](https://cwe.mitre.org/data/definitions/561.html), CWE-561. Meaning extended here: The weakness is about code that can never run; we also count a declaration that nothing cites.

Checked by: rule `unused-name`; `--structure`: components never called.

### `one-role-per-folder`

A folder has one role, and its name says it.

Why: The name is enough to know what the folder holds.

- common practice: [Feature-Sliced Design](https://feature-sliced.design/docs/reference/layers), Layers. Meaning extended here: The source fixes the role of each layer; we ask for one role in any folder.

Checked by: `--structure`: notes on the folders.

### `same-case-names`

Sibling folders and files are written in the same way, and no two names differ only by their case.

Why: A name is then guessed rightly, and means one file on every file system.

- common practice: [Google developer documentation style guide](https://developers.google.com/style/filenames), Filenames and file types. Meaning extended here: The guide advises lowercase and accepts consistency with what exists; we keep the regular writing of the project.

Checked by: `--structure`: faults of the folders.

### `no-injected-command`

A script given to an interpreter holds no value that comes from outside.

Why: The interpreter runs whatever the value contains.

- international standard: [ISO/IEC 5055:2021](https://cwe.mitre.org/data/definitions/77.html), CWE-77.
- public specification: [Common Weakness Enumeration](https://cwe.mitre.org/data/definitions/78.html), CWE-78.

Checked by: rule `injected-command`.

### `no-written-secret`

No password, token or key is written in the project.

Why: Whoever reads the project has it, and its history keeps it.

- international standard: [ISO/IEC 5055:2021](https://cwe.mitre.org/data/definitions/798.html), CWE-798.

Checked by: rule `written-secret`.

### `safe-scripts`

A script runs only what it has checked, talks to the right machine in private, and lets nobody else write its files.

Why: Someone else could otherwise choose what the machine runs.

- international standard: [ISO/IEC 5055:2021](https://cwe.mitre.org/data/definitions/732.html), CWE-732.
- public specification: [Common Weakness Enumeration](https://cwe.mitre.org/data/definitions/494.html), CWE-494.
- public specification: [Common Weakness Enumeration](https://cwe.mitre.org/data/definitions/295.html), CWE-295.
- public specification: [Common Weakness Enumeration](https://cwe.mitre.org/data/definitions/319.html), CWE-319.

Checked by: rule `unsafe-script`.

### `least-privilege`

A scene is allowed only what it uses.

Why: What is allowed for nothing still serves whoever takes over the logic.

- public specification: [Common Weakness Enumeration](https://cwe.mitre.org/data/definitions/250.html), CWE-250.

Checked by: rule `missing-permission`; rule `unused-permission`.
