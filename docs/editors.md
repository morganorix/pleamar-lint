# In an editor

No extension: each editor reads the text output ([output.md](output.md)). Alike findings are grouped by default:
`--each` gives one line per finding, so that the editor marks every place. A fault is `path:line: rule: message`, a
doubt `to verify (level): path:line: rule: message`; faults are shown as errors, doubts as warnings. Paths start from
the project root: run the check there.

Below, `pleamar-lint` is in `PATH`; else write its full path, such as
`~/.claude/skills/pleamar-lint/target/release/pleamar-lint`.

## Neovim

`:make` runs the check and fills the quickfix list (`:copen`, `:cnext`). Put this in `.nvim.lua` at the project root
(with `vim.o.exrc = true` in your configuration), or in your configuration:

```lua
vim.opt.makeprg = "pleamar-lint --each"
vim.opt.errorformat = {
  [[%Wto verify (%*[a-z]): %f:%l: %m]],
  [[%E%f:%l: %m]],
  -- The titles of the levels.
  [[%-G%*[a-z]:]],
}
```

The other lines (the summary, a rule that could not run) stay in the list, without a place to jump to. `:make` checks
what changed since `main`; `:make --all` checks everything.

## VS Code

`.vscode/tasks.json`, then "Tasks: Run Build Task": the faults and doubts show in the Problems panel.

```json
{
  "version": "2.0.0",
  "tasks": [
    {
      "label": "pleamar-lint",
      "type": "shell",
      "command": "pleamar-lint",
      "args": ["--all", "--each"],
      "group": { "kind": "build", "isDefault": true },
      "problemMatcher": [
        {
          "owner": "pleamar-lint",
          "fileLocation": ["relative", "${workspaceFolder}"],
          "severity": "error",
          "pattern": {
            "regexp": "^([^:]+):(\\d+): ([a-z0-9-]+): (.*)$",
            "file": 1,
            "line": 2,
            "code": 3,
            "message": 4
          }
        },
        {
          "owner": "pleamar-lint-doubts",
          "fileLocation": ["relative", "${workspaceFolder}"],
          "severity": "warning",
          "pattern": {
            "regexp": "^to verify \\([a-z]+\\): ([^:]+):(\\d+): ([a-z0-9-]+): (.*)$",
            "file": 1,
            "line": 2,
            "code": 3,
            "message": 4
          }
        }
      ]
    }
  ]
}
```

A file whose path holds a `:` is not recognised.
