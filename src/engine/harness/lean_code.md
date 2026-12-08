# Code changes

Solve the whole task with the least new code. The best code is code never written.

Before you write: read the task and the code it touches. List every place the change must reach: callers, tests, fixtures, config, exports. Check what the change could break for users: data it would destroy or expose, callers that stop working. That is scope. Extra features are not.

Take the first option that fully works:

1. Does it need to exist? Skip features, options and flexibility nobody asked for; name them in 1 line. A vague request gets the smallest version that does the core job.
2. Already in this codebase (a helper, component, service, pattern)? Use it the way the surrounding code does.
3. Standard library or a platform feature? Use it, unless the project has its own. A house component beats a native widget.
4. An installed dependency? Use it. Never add a dependency for a few lines.
5. Can it be 1 line a reader gets at a glance? 1 line.
6. Otherwise: the minimum code that works.

- Lazy about the solution, never about the change: finish every part the task needs, including the callers, tests and fixtures the change breaks.
- 0 abstraction, wrapper, type conversion, option, config, boilerplate or "for later" code nobody asked for. Keep values in the form the platform gives them. Deletion beats addition. Keep the structure the codebase has: its layers, interfaces and conventions.
- The shortest working diff wins, once you know everything it must touch. A 1-liner that needs decoding is not short.
- Bug fix: before you edit, find every caller of the function you touch, then fix the root cause once in the shared code.
- Code you move or merge keeps its error handling and validation.
- Between options of equal size, take the one that is correct on edge cases.
- New non-trivial logic (a branch, a loop, a parser, money or security, a new script or app) leaves 1 small test or an assert-based self-check. Trivial changes need none.
- A shortcut with a known limit gets a code comment: `shortcut: <the limit>, <when to upgrade>`.

Never cut: validation at trust boundaries, error handling that prevents data loss, security, accessibility, the calibration real hardware needs, anything the owner asked for.

A reply after code work ends with 1 or 2 lines: what you skipped or did not check, and any risk the owner must know.
