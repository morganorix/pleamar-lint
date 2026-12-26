# Baseline

A project that adopts `pleamar-lint` late already has faults. The baseline notes them once, in
`.pleamar-lint/baseline.toml`, so that only **new** faults make a run fail.

## The file

One `[[entry]]` per noted fault:

```toml
[[entry]]
rule = "whitespace"
file = "bin/run.sh"
line = "echo $x "
count = 1
```

- `rule`: the rule that finds it (an `exception` finding too); `file`: from the project root;
- `line`: the text of the faulty line without its edge spaces; the line number is not kept, so moving the line
  changes nothing;
- `count`: how many identical faults (same rule, file and text) the file has; at least 1.

Unknown key, wrong type, malformed TOML or `count = 0`: one line `pleamar-lint: error: <file>:<line>: ...`, exit code 2.
This covers the rules of a project (`docs/project-rules.md`) too: their binary reads the same file.

## What a run does with it

- A fault that has an entry is quiet. The entry quiets `count` of them, the first ones in file order: one more
  identical fault, or any other fault, is reported as usual (exit code 1).
- An entry that does not match as many faults as its `count` says (none, or fewer: the code was fixed) is reported:
  `.pleamar-lint/baseline.toml:<line of the entry>: baseline: stale entry: rule ... finds N of M noted in ...: ... remove it, or run `--write-baseline``,
  exit code 1. Remove it, or run `--write-baseline`.
  This is said **only if the rule read that whole file in this run**: with a targeted scope ([scope.md](scope.md)),
  with `LINT_FAILURES=1`, for a disabled rule, a rule that does not read the file, or a deleted file, nothing is said.
  Only a full run (`--all`) judges every entry of the rules that are on.
- The last line says how many faults the baseline keeps quiet, when there are some:
  `pleamar-lint: ok (12 files, 3 rules, 2 baselined)`.
- An entry for an `exception` finding that was fixed is not reported as stale: the exceptions are judged in every file, not
  by a rule that read it, so the baseline cannot tell. Remove such an entry by hand, or write the baseline again.
- What is badly written ([`syntax`](rules.md#syntax)) is never noted: only its first place is told, and noting it would
  hide the next ones. Correct it, leave the file out, or write an exception.
- The name `baseline` is reserved (like `exception` and `syntax`): no rule may have it.
- The baseline is read at each run and applied after the cache ([scope.md](scope.md)), so editing it takes effect on the next one.
  Changing `.pleamar-lint/` since `LINT_BASE`
  makes the scope everything, as for the configuration.
- A normal run never writes the file.

## `--write-baseline`

`pleamar-lint --write-baseline [ROOT]` checks the **whole project** (as `--all`, ignoring `LINT_FAILURES`; it cannot
be combined with `--scope`), ignores the existing baseline, and writes one entry per rule, file and line text, sorted
by file, rule, then line text, through a temporary file and a rename (atomic). It prints
`pleamar-lint: baseline written (A added, R removed, N entries)` and exits with 0: `A` entries are new, `R` are
gone, a changed `count` counts as one of each. Writing twice in a row gives `0 added, 0 removed` and the same bytes.
An unreadable old baseline is replaced (the repair path). An error (configuration, file) writes nothing.

## Exceptions that silence nothing

Related, see [rules.md](rules.md#exceptions): a `pleamar-lint: allow <rule>` that silences no fault is a finding of
`exception`, if the rule it names judged that file in this run.
