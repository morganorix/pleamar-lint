# pleamar-lint

Claude Code skill: a fast, low-token linter for pleamar projects (work in progress).

- Use: [SKILL.md](SKILL.md); configuration: [docs/config.md](docs/config.md); rules: [docs/rules.md](docs/rules.md); scope and cache: [docs/scope.md](docs/scope.md); baseline: [docs/baseline.md](docs/baseline.md); external tools (luau-lsp, ShellCheck): [vendor/README.md](vendor/README.md).
- Build: `nice -n 19 cargo build --release -j 2`. Every check: `tests/verify.sh`.
