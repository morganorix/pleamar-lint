# Review what a lint cannot judge

For Claude, on request, after a change. The rules of the lint judge a line; this page is for what needs a reading:
the split into files, what a file is responsible for, the direction of dependencies, whether a comment helps.

## Scope

Only what changed: `git diff --name-only <main branch>...HEAD`, then `git diff` of those files. Do not read the
rest of the project, and do not review code that was already there.

## Questions

For each file that changed, answer yes or no, and say why only when the answer is bad:

1. **Responsibility.** Can the file be described in one sentence without "and"? If not, what would be split out?
2. **Split.** Is a function or a component too long to read at once, or a file made of parts that never meet?
3. **Dependencies.** Does the file use only what is below it (`core` ← `model` ← `service` ← `controller`, or the layers
   of the project)? Does something below now know something above?
4. **Comments.** Does each comment say what the code cannot (why, not what)? Does one repeat its code, or lie about it?
5. **Names.** Does a name say what the thing is, parameters and loop variables included (the naming rules do not
   read them, [naming.md](naming.md))? A reader who has not seen the change: would they guess it?
6. **Copies.** Does the change copy code that exists elsewhere in a slightly different form?

## Output

One line per remark, nothing else, `file:line: question: remark`:

```
src/Controller/Menu.luau:42: dependencies: requires src/View/Theme.luau, which is above it
src/Core/Text.luau:10: comments: says "loop over items", the code already says it
```

No remark: one line, `review: nothing to say`. Do not change files unasked: the user decides which remarks to follow.
