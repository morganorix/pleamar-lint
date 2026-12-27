# Fixing: `--fix`

`pleamar-lint --fix` corrects the faults that can be corrected without changing what the code does, then prints what
is left, as an ordinary check, with its exit code.

```sh
pleamar-lint --fix                       # the current change, as for a check
pleamar-lint --fix --all                 # the whole project
pleamar-lint --fix bin/a.sh lib/b.luau   # these files, checked whole
pleamar-lint --fix --dry-run             # show the changes as a diff, write nothing
```

A folder given as argument is the root of the project; any other argument is a file of that project. A named file
that is a symbolic link is left alone.

## What is corrected

| Rule | Correction |
|---|---|
| `whitespace` | spaces and tabs at the end of a line are removed |
| `exception` | a `pleamar-lint: allow` comment that silences no fault is removed: the comment alone when it follows code, the whole line when it stands alone; a note written before the marker is kept |
| `luau-types` (`SameLineStatement`) | the statements of one line go on their own lines, with the same indentation |

One comment holds one marker: a comment with a second marker is left as it is.

## What is never corrected

- A space at the end of a line inside a text: Luau `[[ ]]`, `[=[ ]=]` and interpolated texts, heredocs, shell texts
  between quotes over several lines, `\ ` in a script, texts of a `.plm`.
- Tabs that are not at the end of a line: no width can be proven. The indentation is never touched.
- A body written on one line (`if x then y() end`), and any statement where the cut is not certain. A line cut in
  part is not counted as fixed: what is left of it is reported.
- A line that an exception covers (its own or the one above) is not split: the exception would cover less.
- An exception line right under another exception: without it, the one above would silence the next line.
- A fault listed in the baseline: it has been accepted. A line with the same text as an entry of its file keeps its
  exception and is not split, whatever the rule: its text is what the baseline recognises.
- A rule in report mode, unless its file is named on the command line.
- Every other rule.

This follows ESLint, Ruff and Clippy: only corrections that are certain are applied, accepted faults stay.

## The proof

Each corrected file is compared with its original before it is written, without git: a `.plm` as `--same-code` does,
a `.luau` as `--same-logic` does (with `luau-compile`), a shell script by its text outside comments and end spaces
(a script gets the first two corrections only). The exception markers are neutralised on both sides of this
comparison, since they are what is being removed. When the proof fails or cannot be made (tool missing, other kind of
file), the file stays as it is and a line says why:

```
pleamar-lint: not fixed: notes.md: no proof for this kind of file
```

The same line is printed for a named file that no rule reads, and for a file that cannot be written: the others are
still corrected.

Run afterwards, `--same-code HEAD` counts removed exception markers as a difference, and a `.luau` whose statements
were split is proven by `--same-logic HEAD`, not by `--same-code`.

## Writing

The file is read again just before it is written and left alone if it changed meanwhile. It is replaced through a
temporary file beside it, keeps its permissions and its `\r\n` line ends; a symbolic link is never replaced.
A second run changes nothing.

## Output

After the corrections, one line, `pleamar-lint: fixed: 3 faults in 2 files`, then the check of what is left.
With `--format json`, `summary` has `"fixed":{"faults":3,"files":2}` and the lines about files left go to the error
output.

With `--dry-run`: a unified diff, the files that would be left, and the same count marked
`(dry run, nothing written)`. The exit code is 1 when there is something to change, 0 when not, 2 when a rule could
not run (as `ruff --diff`).

`--fix --dry-run` is refused with `--format json` and `--format github`, and `--fix` with `--write-baseline`, `--plan`, `--scope`, `--init`, `--trust`, `--rename` and the `--same-*` options.
`--dry-run` goes with `--rename` or `--fix` only.
