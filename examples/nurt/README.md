<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           examples/nurt/README.md -->
<!-- Responsibility:   Describes the example Nurt programs of the directory and how to run them. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Example programs

Complete Danaco Nurt programs to copy and adapt. Each file starts with
`params { … }`, so the values are given on the command line:

```text
nurt run clean-old-logs.nurt dir: "/var/log/app" days: 30 dry
```

| File | Task | Changes files |
|---|---|---|
| `clean-old-logs.nurt` | removes log files older than a number of days; `dry` only lists them | yes, kept in the trash |
| `compress-old-logs.nurt` | compresses old log files of one directory | yes, kept in the trash |
| `rename-in-go-project.nurt` | replaces a text in every Go file and keeps the change only when the build succeeds | yes, rolled back on a failed build |
| `largest-files.nurt` | lists the largest files of a directory tree | no |
| `archive-sources.nurt` | packs the `src` directory of a project into a Zstandard tar archive | creates the archive |

The test `every_example_program_binds` of `crates/nurt-core/tests/doc_examples.rs`
binds every program of this directory, and the page *Use cases* of the site
shows them in the section *Ready-made programs*.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
