# Renaming and proving

`pleamar-lint` renames identifiers across a project, then proves what the change did. These commands read
only `[project] ignore` in `config.toml` ([config.md](config.md)), work without that file, and do not build
the rules of the project. They need the project to be a git repository.

## Steps

1. Commit, so that there is a version to compare with.
2. Write a map: one `old new [glob]` per line, `#` for a comment. Without a glob the name is replaced
   everywhere; with one, only in the matching files (`*` also crosses `/`).

   ```
   bt_on bluetooth_on          # everywhere
   w width src/bar.plm         # this file only
   ```

3. `pleamar-lint --rename MAP --dry-run`, then `pleamar-lint --rename MAP`.
4. Prove: `pleamar-lint --same-names HEAD`, `pleamar-lint --same-logic HEAD`.

## `--rename MAP [--dry-run]`

Whole names are replaced in `.plm`, `.luau`, `.sh`, `.py`, `.rs`, `.toml`, `.md`, `.json`, `.fish` files and files
without an extension, tracked or untracked (ignored ones left out). `.git`, `[project] ignore`, symbolic links
and files that are not UTF-8 are never touched. A name stops at the letters of every alphabet, combining marks
included. A warning lists the other text files (`.lua`, `.js`, `.yaml`…) that hold an old name: they are not
changed. Everything is checked before anything is written. Refused, one
line each, exit code 1, nothing written: an unreadable line, a name with two new names, a new name already in a
file, two names that would become one. Each file is written through a temporary file and keeps its permissions.
Run again, a map replaces nothing; a map that chains names (`a b`, then `b c`) would replace again: a
warning says so.

## Proofs: `BASE` or `BASE..AFTER`

Without `AFTER`, the working copy, untracked files included. One `file:line: genre: message` line per deviation
(no line when there is none), then one summary line. Exit code 0: proven; 1: not proven; 2: error (unknown
reference, missing program, unreadable file, Luau that does not compile), never a proof. A file added or removed
is a deviation. What `[project] ignore` names is not read.

- `--same-names` (`.plm`, `.luau`): only names changed, comments aside. `merged` (two old names became one) and
  `different` (something else changed) prevent the proof; `split` (one name became several) is only shown.
  Admitted cases go in `.pleamar-lint/admitted-names.txt`, one `file name # reason` per line, `name` being the
  new name of a merge, or `*` for the differences of the file. A line without a reason admits nothing.
- `--same-logic` (`.luau`): both versions compile to the same instructions (`luau-compile --text -O1 -g0`, where
  locals have no name). Fields, methods, globals and texts may be renamed; `split` and `merged` show those that
  did not keep one name each.
- `--same-code` (`.plm`, `.luau`, `.sh`, `.bash`, `.py`, `.fish`, and any file starting with `#!`): only comments,
  blank lines and edge spaces changed. Indentation counts in Python, as do the texts of strings written over
  several lines and of here-documents (`<<END`). The comments of another interpreter (`#!/usr/bin/env node`)
  are not told apart: every line counts. In doubt, not proven: where strings and commands cannot be followed for
  sure (a `case` in `$( )`, a backslash in `` ` ` ``, the quote of an f-string used again in its fields), every
  line counts to the end of the file. Directives (`//!`, `--!strict`, `pleamar-lint: allow`, `#!`, and `shellcheck` on a
  line of its own) count as code.
