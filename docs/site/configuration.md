---
title: Configuration
order: 8
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/configuration.md -->
<!-- Responsibility:   Describes the configuration format `nurt-config/1`: the files, their order and the keys. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Configuration

The format is `nurt-config/1`. The complete list of keys with types and defaults is in the [specification](../../spec/configuration.md); the schema is printed by `nurt schema config`.

## Files

| System | System file | User file | State directory |
|---|---|---|---|
| Linux | `/etc/nurt/nurt.toml` | `$XDG_CONFIG_HOME/nurt/nurt.toml` (default `~/.config/nurt/nurt.toml`) | `$XDG_STATE_HOME/nurt/` |
| macOS | `/Library/Application Support/Nurt/nurt.toml` | `~/Library/Application Support/Nurt/nurt.toml` | `~/Library/Application Support/Nurt/` |
| Windows | `%PROGRAMDATA%\Nurt\nurt.toml` | `%APPDATA%\Nurt\nurt.toml` | `%LOCALAPPDATA%\Nurt\` |

A project may contain `.nurt.toml`.

## Recipes

Programs saved with the command `recipe` are kept in two files: `recipes.toml` in the directory of the user file of the configuration, for the account, and `.nurt.recipes.toml` in the project, which is meant to be committed with it. A name is looked up in the project first and then in the account. The files are written by `recipe save` and `recipe remove`, which the trash can undo, and can be read and edited by a person; the format `nurt-recipes/1` is in the [specification](../../spec/recipes.md). A recipe of a project comes with a repository and runs under the checks of any program: `recipe show` prints it before `recipe run` runs it.

## Precedence

Later levels override earlier ones:

1. built-in defaults
2. the system file
3. the user file
4. `.nurt.toml` of the project
5. the file named by `NURT_CONFIG`
6. the variables `NURT_*`
7. the parameters of the call

## Project files

`.nurt.toml` may set `scope.base`, `scope.project_roots`, `report.*` and `run.*`, and `trash.*` for trusted projects only. The keys `scope.trusted_projects`, `scope.trust*` and `service.*` in a project file are ignored and reported as `trust_config_ignored`.

## Keys used in the documentation

| Key | Variable | Default | Meaning |
|---|---|---|---|
| `syntax.variant` | `NURT_SYNTAX` | `a` | notation in which nurt writes and formats programs: `a` words (`find "C:/logs" glob: "*.log"`), `b` calls (`find("C:/logs", glob: "*.log")`), `c` names (`find path="C:/logs" glob="*.log"`) |
| `syntax.tolerant` | `NURT_SYNTAX_TOLERANT` | `true` | accept the syntax of the other variants |
| `correction.enabled` | `NURT_CORRECTION` | `true` | corrections of the form |
| `nurt-trash.enabled` | `NURT_TRASH` | `true` | trash of changes |
| `nurt-log.max_ops` | `NURT_LOG_MAX_OPS` | `30` | operations kept |
| `nurt-trash.max_age` | `NURT_TRASH_MAX_AGE` | `"24h"` | age of the operations kept |
| `nurt-log.session_idle` | none | `"4h"` | time without an operation after which a session has ended; the limits above do not apply to the newest operations of a session that has not ended |
| `nurt-log.session_max_ops` | none | `500` | number of these newest operations |
| `nurt-trash.max_size` | `NURT_TRASH_MAX_SIZE` | `"10%"` | size of the trash of a volume, between 2 GiB and 50 GiB when it is a percentage |
| `run.timeout` | `NURT_RUN_TIMEOUT` | `"0s"` | time limit of `run`; `0s` is no limit |
| `output.language` | `NURT_LANGUAGE` | `"en"` | language of `help`, `describe`, the messages of errors and the notes of a result (`en` or `pl`); codes and programs are never translated |
| `output.color` | `NURT_COLOR` | `"auto"` | colours of the output: `auto` in a terminal only (files and pipes get plain text), `always`, `never` |
| `session.id` | `NURT_SESSION` | none | session identifier in the trash |
| `session.prompt` | none | none | format of the left prompt of the interactive session, for example `"{dir}{git: (\|)} {sigil} "` |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
