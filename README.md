# pleamar-lint

Claude Code skill: a fast, low-token linter for pleamar projects (work in progress, plan: ~/pleamar/.claude/plan.md).

- Use: [SKILL.md](SKILL.md); configuration: [docs/config.md](docs/config.md); rules: [docs/rules.md](docs/rules.md); scope and cache: [docs/scope.md](docs/scope.md); baseline: [docs/baseline.md](docs/baseline.md).
- Build: `nice -n 19 cargo build --release -j 2`. Every check: `tests/verify.sh`.
