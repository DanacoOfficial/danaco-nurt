---
name: comparisons
description: Compare directories, branches, versions of a file and two runs, and compute sums and distributions, in one call whose result starts with a conclusion.
commands: [diff, git.diff, summarize, group, search, find, project.check]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/comparisons.md -->
<!-- Responsibility:   Guide: compare directories, branches, versions of a file and two runs, and compute statistics, with a conclusion in the first line. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.13, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# comparisons

A comparison or a statistic is one call, and its result starts with the answer
in one sentence: the first line of the text ends with the conclusion, and the
records follow. A result that was cut by `limit` has no conclusion, because the
sum of a part says nothing true about the whole.

## Directories and versions of a file

`diff` compares two directories by relative path (`added`, `deleted`,
`renamed` and the changed files) and two versions of a file by lines. With
`stat: true` the result is one record per file with the lines added and
removed.

```nurt
diff "/srv/release/1.0" "/srv/release/1.1" stat: true
```

The first line ends with `3 files changed: 1 new, 2 modified, +35 −3 lines`.
The hunks of two files end with `3 hunks in 2 files: +12 −3 lines`.

```nurt
diff "/srv/app/config.old.toml" "/srv/app/config.toml"
```

## Branches

`git.diff` compares two revisions in the same form, file by file; with
`stat: true` it gives only the numbers of added and removed lines of each
changed file.

```nurt
git.diff "/home/user/repo" from: "main" to: "feature" stat: true
```

## Two runs

`project.check` compares the diagnostics of a run with the previous run of the
directory: `new` and `fixed` for each step, and `unchanged since ck-4` for an
error that was there before. A failed run names the step, the first
diagnostics and `rerun`, the program that runs only that step again.

```nurt
project.check steps: [build, test]
```

## Sums, distributions and the largest

`summarize` gives the number of values, the total, the range and the average
of a field, and groups with `by`. The conclusion of the statistics of a field
is `size: 12 values, 3.2mib in total, 10b to 1.1mib, 270.5kib on average`; the
conclusion of groups is `3 groups hold 12 records; the largest is src (7)`.

```nurt
find "/home/user/project" |> summarize size
```

```nurt
find "/home/user/project" |> summarize by: extension
```

## Lines of code for each directory

The lines of the files of a tree for each directory come from one call. The
records of `search` have a `path`, and `by: directory` is the directory of the
path.

```nurt
search /^/ "/home/user/project/src" glob: "**/*.rs" |> summarize by: directory
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
