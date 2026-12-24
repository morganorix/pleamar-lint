# The map of a project: `--structure`

```sh
pleamar-lint --structure [ROOT]
```

It shows which pieces a project has, who calls them and which are generic. It is a description, not a check: it
gives no advice, adds no rule, and writes nothing in the project. Exit code 0 when the map is shown, 2 for a wrong
command line or a file that cannot be read.

It needs no `config.toml`. When there is one, `[project] ignore` is respected. `--structure` goes with no other
action, nor with `--all`, `--scope`, `--fix`, `--write-baseline` or `--format json|github`.

## What the map says

- A **unit** is a `component`, a `part`, or the root of a `scene`. Two units of the same name in two files are two
  units; the path is then written after the name.
- The project is read from each `scene`, through `import` (with or without `as`), `import scene`, `uses scene`,
  `include`, `mount` and `lib:`
  ([language reference, §5 to §5.2](https://github.com/k4ditano/pleamar/blob/main/docs/11-language-reference.md)).
- First a summary: how many scenes, components and parts, the components by role, the unresolved calls and, counted
  apart, the names that may be of the engine's library.
- Then for each scene, in this order: generic components, shared components, components of one caller (or none), then
  parts and the root. They are grouped by folder; each line gives the name, `file:line` and the role. A unit that an
  earlier scene already showed is only counted.
- Then what no scene reaches, the totals, the unresolved calls and the names that may be of the engine's library. At
  most five callers and five names used are written on a line.

## How a role is deduced

| Role | When |
|---|---|
| generic | at least two distinct units call it, and it uses no state of a scene |
| shared | at least two distinct units call it, and it uses state of a scene (the names are given) |
| only called by X | one unit calls it. This is not a fault |
| never called | no unit calls it. In a folder that a `pleamar-lib` manifest declares, it may be there for other projects; in a file that a scene reaches, it is dead code; else no scene reaches it (the line says whether that file is a library) |

**State of a scene**: a name that the scene (its files that are not libraries) declares and that holds something
that changes: `fact`, `prop`, `pose`, `model`, `text`, `image`, `event`, `measure`, `hints`, `pages`, `gesture`, a
zone, `windows`, a `service` (its name after `as`, else the name of the service: `bluetooth.on`,
`audio.level.level`), a `mount` with `as`, and a `let` that reads one of these. A constant `let`, a name of the
component's own library and a name that always exists are not state.

**Using it** is any of these, and one is enough for a component not to be generic:

- reading it;
- writing it (`open = 1`, `open += 1`, `slide: 1` in a rule, a layer or a gesture, `follow`, `toggle open`);
- emitting one of its events (`emit done`);
- listening to it (`on done`, `on change open`, `on press stage` with a zone of the scene).

What the component receives as a parameter or declares itself does not count.

## Unresolved calls

A call is linked to a component only when the files say which one: the file is missing, no file declares the name,
the files that declare it are not imported there, or several declare it. Such a call is listed at the end with its
`file:line` and counted; it is never guessed. The names of the libraries built into the engine (`pleamar:ui`) are
not known here: their calls are listed and counted apart.

## Limits

- The role is read from the code as it is now. A component meant to be generic that is called once is told as of
  that caller.
- Only what a component uses itself counts: not what the components it calls use.
- A value of a choice that has the name of a state (`page == drift`, with a `model drift`) is listed as used.
- What the engine publishes under the name of a surface, a layout or an input (`panel.width`, `list.scroll`) is not
  counted as state.
