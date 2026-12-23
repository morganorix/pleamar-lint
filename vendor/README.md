# Vendored tools

`install.sh` downloads three programs into `vendor/linux-x86_64/` or `vendor/linux-aarch64/` (ignored
by git). It checks the
SHA-256 of each archive and refuses to install when it differs. Run it again: nothing is downloaded
when the tools are already in place. Other platforms: it prints one error line.

On aarch64, Luau publishes no `luau-compile` program: the script says so and installs the two others.
To have it (for `--same-logic`), build it, then copy it into `vendor/linux-aarch64/` or `PATH`:

```sh
git clone --depth 1 --branch 0.749 https://github.com/luau-lang/luau && cd luau
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --target Luau.Compile.CLI
```

| Tool | Version | Licence | Source |
|---|---|---|---|
| luau-lsp | 1.71.0 | MIT | https://github.com/JohnnyMorganz/luau-lsp/tree/1.71.0 |
| luau-compile | 0.749 | MIT | https://github.com/luau-lang/luau/tree/0.749 |
| ShellCheck | 0.12.0 | GPLv3 | https://github.com/koalaman/shellcheck/tree/v0.12.0 |

ShellCheck is a separate program, run as its own process; `pleamar-lint` is not linked with it.
Its source for this exact version is at the link above.

Variables: `VENDOR_MIRROR` replaces `https://github.com` in the download addresses (tests);
`PLEAMAR_LINT_VENDOR` names the folder where `pleamar-lint` looks for the tools (else this
`vendor/<platform>/` — that of the folder where the program was built, or of the skill folder when the
program is in its `target/release/` — then `PATH`).
