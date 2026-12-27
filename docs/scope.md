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

Rules that compare several files read all their files as soon as one of them changed (and are served from the cache when
none of those files, nor anything else they rest on, differs from the run that was remembered). A rule whose `references` file
changed reads all its files too.

## When everything is checked

`LINT=all` or `--all`, on request. Automatically, with the reason on the line, when:

- git is missing or fails (not a repository, unknown `LINT_BASE`, a partial clone that lacks the old version of a file:
  the lint downloads nothing);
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

What the rules found in a file is remembered under `$(git rev-parse --git-dir)/pleamar-lint/` (never committed, one per
worktree), keyed by the SHA-256 of its content, its path, the program, the names of all the configured rules (an exception
may give each of them) and, for each rule that judged it, its settings and its own reference files. It is then not judged
again by the rules that check one file. `LINT_CACHE=0` turns the cache off. Without a repository there is no cache.

The settings of a rule are its whole table (`kind`, `files`, `options`…), without the comments, the layout and the order of
the keys. So a comment added to the configuration costs nothing, and a changed option makes only the files of its rule be
judged again: the scope is then everything, but the results of the other rules come from the cache.

Past 10 000 remembered results, those that were not used for the longest time are forgotten, down to 8 000.

Faults and doubts are remembered alike: they are shown again at each run without running the rules, until something in the
key changes. An entry that cannot be read back whole is not believed: the rules look again.

A finding quotes the line it is about, so that line is written there too, and stays until it is forgotten, even once the
file has changed. A secret that the lint recognizes in the files the rule judged is taken out first; one that it does not
recognize there is written as it is. The folder is inside git's own, on this machine only: remove it to forget everything.

[The baseline](baseline.md) is applied after the cache, to what comes from it as to the rest: neither can hide the other (a
stale entry is found even when the result of its file is remembered).

The answer of `--structure` is kept there too, whole ([structure.md](structure.md)).

### Rules comparing several files

Their result is remembered too, under a key made of the program, the names of all the rules, the name and the settings of
the rule, the path and content of **every file it is given** (a reference file included) and what the rule
declares reading besides (`Rule::cache_inputs`: an external program, a variable). Any change to one of them is another
key: the rule runs again.

`file-dependency`, `missing-permission` and `unused-permission` also ask whether a file they are not given exists (an ignored or excluded one).
Each question is remembered with its answer, and asked again before the result is used: one different answer, and the
rule runs again.

`Rule::cache_inputs` returns `None` by default. For a rule comparing several files that means "undeclared": it is not
cached, since it might read anything (a program, a variable). The rules of the program (`duplicate`, `same-value`,
`similar-code`) declare `Some(vec![])`: nothing besides their files. For a rule checking one file `None` changes nothing (it judges
its file alone); `Some(parts)` adds the parts to the key. See [project-rules.md](project-rules.md).

### Rules that run a tool

`shell-check`, `luau-types` and `scene-check` run one process per file (per scene for the last), several at once ([as many as the
machine allows](project-rules.md#several-rules-at-once)). What the tool said for a file is remembered **even when it found faults**
(under `pleamar-lint/output/` of the git folder; a file the baseline covers does not run the tool again). The key is
made of the program of the tool (its content), the options, the path and content of the file, and what the result
depends on: the files it sources (`shell-check`), the modules it `require`s, transitively, and the content of the
definitions (`luau-types`). Each part is written with its length. A remembered output that cannot be read back whole is
not believed: the tool runs again. `scene-check` keeps nothing: `pleamar --check` reads libraries outside the project,
that no key names, and has its own cache. `LINT_CACHE=0` turns the cache off. Without a repository outputs are not kept (the
definitions are, in the temporary folder).

For `luau-types` the key also holds the `.luaurc`, `.config.luau` and `.robloxrc` files that luau-lsp looks for in the
folder of each file and in every folder above it, up to `/`, whether they exist or not (`tests/declared_reads.rs` checks
that every file the tools read is declared).

A tool that cannot run does not hide the other rules: their findings come first, then one error line per such rule, exit
code 2. Nothing is kept for that rule, `--write-baseline` is refused, and `LINT_FAILURES=1` runs that rule again.

## Retry

`LINT_FAILURES=1` runs only the rules that had findings at the last run, on the scope and on the files that failed.
With nothing recorded, or after a green run, every rule runs. A failed `exception` or `syntax` keeps every rule.
