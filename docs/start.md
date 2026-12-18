# Start on a project

For Claude, the first time the skill is used on a project. Three steps, then the usual run.

## 1. The program (once per machine)

In the skill folder:

```sh
cargo --version                    # 1.88 or newer; missing: tell the user to install Rust (https://rustup.rs); do not install it unasked
cargo build --release              # about a minute
vendor/install.sh                  # luau-lsp and ShellCheck, checked by SHA-256; Linux x86_64 only
```

`vendor/install.sh` downloads two programs: say so before running it. On another platform, put `luau-lsp` and
`shellcheck` in `PATH`, or leave `shell-check` and `luau-types` out of the configuration.

## 2. The configuration (once per project)

Without `<project>/.pleamar-lint/config.toml` nothing runs. Look at the project first:

```sh
git ls-files '*.plm' '*.luau' '*.sh'          # what there is
git grep -lE '^#!.*\b(sh|bash)\b'             # scripts without the .sh extension
git branch --show-current                     # main branch not called `main`: LINT_BASE=<its name>
```

Write this, keeping only the rules whose files exist, with the real names:

```toml
[rules.whitespace]
files = ["**/*.plm", "**/*.luau", "**/*.sh"]

[rules.luau-global]
files = ["**/*.luau"]

# One rule per scene: `files` are the Luau files that scene loads.
[rules.luau-types]
files = ["menu.luau", "src/**/*.luau"]
options = { scene = "menu.plm" }

[rules.shell-check]
files = ["**/*.sh", "bin/*"]
```

- `luau-types` needs `pleamar`: in `PATH`, else `PLEAMAR=/path/to/pleamar`. Several scenes: one rule each,
  `[rules.types-bar]` with `kind = "luau-types"`.
- `shell-check`: leave out what is not `sh` or `bash` with `exclude` (Python, fish).
- Nothing else by default. `literal-outside-let` and the generic kinds (`rules.md`) carry a convention of the
  project: propose them only when the project already follows it, or when the user asks.

## 3. The first run

```sh
<skill folder>/target/release/pleamar-lint --all
```

- A configuration error is one line with its place: fix it and run again.
- Findings: show the user how many, by rule, and the likely real bugs first. Do not fix them all unasked.
- To start from the present state, `--write-baseline` keeps them quiet and reports only new ones
  ([baseline.md](baseline.md)). Ask first: it hides real faults too.
- Commit `.pleamar-lint/` with the project.

From then on: `pleamar-lint` after each edit, as in [SKILL.md](../SKILL.md).
