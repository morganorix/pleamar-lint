# pleamar-lint

[![Ko-fi](https://img.shields.io/badge/Ko--fi-Support-FF5E5B?logo=kofi&logoColor=white)](https://ko-fi.com/morganorix)

A [Claude Code](https://claude.com/claude-code) skill that checks the code of a [pleamar](https://github.com/k4ditano/pleamar)
project: scenes (`.plm`), logic (`.luau`) and shell scripts. One line per fault, only on what changed, so that Claude
checks its work often without spending many tokens.

## Install

Needs Linux, git, [Rust](https://rustup.rs) 1.88 or newer and `pleamar`.

```sh
git clone https://github.com/morganorix/pleamar-lint ~/.claude/skills/pleamar-lint
```

Then, in your project, ask Claude: "set up pleamar-lint on this project". It builds the program, writes a starting
configuration for your files and shows what it finds ([docs/start.md](docs/start.md)).

The two tools it runs, luau-lsp and ShellCheck, are installed by a script for x86_64 only
([vendor/README.md](vendor/README.md)); elsewhere, install them yourself.

## What it checks

- Types of the logic against the real names of the scene (luau-lsp), and shell scripts (ShellCheck).
- Global variables, numbers outside `let`, stray spaces ([docs/rules.md](docs/rules.md)).
- The conventions of your project, described in its configuration ([docs/config.md](docs/config.md)) or written as small
  Rust rules ([docs/project-rules.md](docs/project-rules.md)).
- Faults already there can be noted, so that only new ones are reported ([docs/baseline.md](docs/baseline.md)).

It also runs without Claude: [SKILL.md](SKILL.md) gives the commands. To work on it: `tests/verify.sh` runs every check.

## Support

If pleamar-lint helps you, you can support it:

[![Support me on Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/morganorix)

MIT licence. ShellCheck (GPLv3) and luau-lsp (MIT) are separate programs, downloaded from their own releases.
