---
command: program.find
group: program
summary: Locate programs in PATH, in the order the system resolves them.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/program.find.md -->
<!-- Responsibility:   Documents program.find. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# program.find

## Synopsis

```text
program.find <name>... [name: value]...
```

## Description

`program.find` resolves each name in the directories of `PATH` in the order the operating system uses and emits one `program_location` record per name, in the order of the arguments. It starts a pipeline and accepts no input. Repeated names are reported once.

A name that resolves gives `found: true`, the first matching file in `path` and, with `all`, every match in `all_paths`. A name that does not resolve gives a record with `found: false` and no path; the command does not fail. On Windows the extensions of `PATHEXT` are tried in order and names are compared without regard to case; on macOS names are compared without regard to case; on Linux and other Unix systems the comparison is exact and only files with an execute permission are matched. A symbolic link in `PATH` that points to another program in `PATH` is reported with the field `alias_of`.

A name that contains a path separator, such as `./tool` or `bin/tool`, is not searched in `PATH`; the file is checked as it is, a relative name relative to the base directory of the request.

`program.find` reads only the directories of `PATH`; it does not build the program index unless `versions` is `true`. With `versions` the version comes from the program index: from the package database, the application entry or a catalog, and `version_source` names which of `package`, `app` or `catalog` gave it. A located program that these sources give no version for is asked once: it is started without a shell, with `--version` (then `-V`), empty input, an empty working directory, `LC_ALL=C`, a limit of 2 seconds and 4 KiB of output, and the first version number of the first 5 lines of its output is the `version`, with `version_source: probe`. The programs that `program.describe` refuses to start (`shutdown`, `reboot`, `dd`, `mkfs*`, the names of `run.irreversible_patterns`, and files outside the search path) are not started, and a program that prints no version has none. Without `versions` no program is started.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `list<text>` | required | Program names. |
| `versions` | `bool` | `false` | Read the version of each located program. |
| `all` | `bool` | `false` | List every match in all_paths. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `program_location` |

Fields of `program_location`: `name`, `found`, `path`, `all_paths`, `version`, `source`, and the additional fields `alias_of` and `version_source` when they apply.

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

Locate two programs.

```nurt example
program.find "git" "rg"
```

```text expected
name  found  path
git   true   /usr/bin/git
rg    true   /usr/local/bin/rg
```

Report the names that are not installed.

```nurt example
program.find "ffmpeg" "gs" "magick" |> filter found == false |> select name
```

Show the installed version of each program with its source.

```nurt example
program.find "python3" "node" versions: true |> select name version version_source
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | No name was given. | Pass at least one program name. |
| `E_CANCELLED` | The execution was cancelled while names were being resolved. | Run the command again. |

## Related

`program.search`, `program.describe`, `program.catalog`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
