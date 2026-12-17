# Targeted scope and cache

## What is checked

The files that differ from `LINT_BASE` (a git reference, `main` by default), untracked ones included, plus the files
that depend on them **by name**, one level only:

| Changed | Dependents |
|---|---|
| a `.plm` line declaring `let`, `spring`, `part`, `component`, `fact`, `prop`, `event`, `model`, `text` or a zone (the header lines of a component count, not its body) | every file citing that name |
| a `.luau` module | the `.luau` files that `require` it (also by `require("folder/" .. name)`) |
| a `.luau` line declaring a function | the `.luau` files citing its name |
| a deleted file | those of all its names |
| a file matching `from` of a `[[scope.links]]` | the files matching its `also` |

Names are whole words `[A-Za-z_][A-Za-z0-9_]*`, of any case; comments count. When in doubt, add files with
`LINT_ADD="f1 f2"` (paths from the root; an unknown one is an error).

Rules that compare several files read all their files as soon as one of them changed. A rule whose `references` file
changed reads all its files too.

## When everything is checked

`LINT=all` or `--all`, on request. Automatically, with the reason on the line, when:

- git is missing or fails (not a repository, unknown `LINT_BASE`);
- the current branch is `LINT_BASE` (after a merge the scope would be empty);
- the program or the configuration differs from the last run;
- `.pleamar-lint/` changed since `LINT_BASE`.

The line is `scope: N files (M changed, K dependents)` (`, A added` for `LINT_ADD` and retried files) or
`scope: all (reason)`; before the findings, or inside the parentheses of the green line.

## `--scope`

Writes only the files of the scope on the standard output, for other tools (targeted unit tests):

- one path per line, relative to the root, `/` separators, sorted, existing files only;
- every changed or dependent file, whether a rule reads it or not;
- when everything is in scope, every file of the project, and `scope: all (reason)` on the error output;
- exit code 0; 2 on error. It records nothing.

## Cache

A file found clean is remembered under `$(git rev-parse --git-dir)/pleamar-lint/` (never committed, one per
worktree), keyed by the SHA-256 of its content, path, program, configuration, reference files and the names of the rules that
judged it. It is then not read
again by the rules that check one file; rules comparing several files always run. `LINT_CACHE=0` turns it off.
Without a repository there is no cache. Past 10 000 remembered results, all are forgotten.

## Retry

`LINT_FAILURES=1` runs only the rules that had findings at the last run, on the scope and on the files that failed.
With nothing recorded, or after a green run, every rule runs. A failed `exception` keeps every rule.
