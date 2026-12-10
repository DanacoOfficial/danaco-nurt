---
command: recipe
group: core
summary: Save a program under a name, and list, show, run or remove saved programs.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/recipe.md -->
<!-- Responsibility:   Reference of the `recipe` command: save a program under a name, and list, show, run or remove saved programs. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# recipe

## Synopsis

```text
recipe <action> [<name>] [name: value]...
```

## Description

A recipe is a program of the language kept under a name. A caller that needs
the same pipeline again does not compose it again: it saves the program once
with `save` and later calls `run` with the name. The operation is chosen by
`action`, as in `git.stash`:

* `save` keeps the program given in `program` under `name`. The program is
  compiled before it is kept, so a program that does not parse or bind is
  refused at once, with the position of the error. Without `mode: overwrite`
  the call fails when the recipe exists, as `write` does. `description` is a
  line of text that `list` shows;
* `list` returns one record for each recipe with `name`, `scope`,
  `description`, `first_line` (the first line of the program) and `shadowed`;
* `show` returns the whole program of one recipe, with its `scope` and the
  `file` that holds it;
* `run` runs the program of one recipe;
* `remove` deletes a recipe.

A recipe is kept in one of two files. In the scope `project` the file is
`.nurt.recipes.toml`: the call takes the nearest file of that name in the base
directory or above it, and a new file is created next to the project file
`.nurt.toml`, or in the base directory when there is none. The file is meant
for a repository. In the scope `account` the file is `recipes.toml` in the
configuration directory of the account, the directory of the user file of the
configuration. A name is looked up in the project first and then in the
account; `scope:` restricts every action but `save` to one of them, and with
`save` it chooses the file (the project by default). A recipe of the project
is data that comes with a repository: it runs under the same checks as a
program that the caller wrote, and `show` prints it before it runs. The text
of the result of `save` and `remove` names the recipe file by its absolute
path, also when the file lies in the base directory of the call; the other
commands write a path below `base` relative to it.

The files are TOML documents of the format `nurt-recipes/1`, written whole by
the command, with the recipes in the order of their names. `save` and `remove`
change one file in one operation of the log, so `undo` restores the file
as it was; `remove` of the last recipe of a file deletes the file. A name has
lower-case letters, digits, `-` and `_`, starts with a letter or a digit and
has at most 64 characters, so it never holds a path separator.

`run` replaces the call by the program of the recipe before anything is
planned. The program is then corrected, bound, planned, approved, limited,
recorded and reported exactly as if the caller had sent it, with the same
call parameters (`base`, `preview`, `script`, `timeout`, `format` and the
others); a recipe has no rights or limits of its own, and a program that
changes the world needs `script: true` when it has several pipelines that do.
The result is the result of the program, with one line below its first line
(the verdict) that names the recipe, for example `recipe build (project)`; with the format `json` the
report is the report of the program and has no such line. A recipe that no
longer binds, for example because a parameter was renamed, fails with the
ordinary binding error, which names the recipe and its file and gives the
position in the program that `show` prints.

A relative path in the program of a recipe resolves against the call parameter
`base` of the call that uses it: `save` compiles the program with the `base` of
its own call and refuses a relative path when the call has none (`E_PATH_RELATIVE`),
and `run` resolves the path against the `base` of the call of `run`. `base` is
an option of the call and not a parameter of `recipe`: written in the program
as `base: "/srv/app"` it is `E_UNKNOWN_PARAM`; give it to the call.

`run` is the whole program of its call. It does not stand after or before
other stages and not inside `when`, `each` or `steps`; use the stages of the
recipe in the recipe itself. The program of a recipe may be a `run` of
another recipe. A recipe that runs itself, directly or through others, is
refused, and so is a chain of more than 8 recipes.

The values of `with` are the parameters of the program. A program that starts
with `params { days: int = 30 }` takes `with: {days: 7}`; the values are bound
to the declared types by the binder, and the text of the program is never
built from them. A name that the program does not declare is
`E_UNKNOWN_PARAM`, a missing parameter without default is `E_MISSING_PARAM`
and a value of another type is `E_TYPE`. A value is written as a literal: text,
number, boolean, size, duration, list or map.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `action` | `enum(save\|list\|show\|run\|remove)` | required | Operation: save keeps a program under a name, list shows the recipes, show prints one program, run runs it and remove deletes it. |
| `name` | `text` | none | Name of the recipe: lower-case letters, digits, - and _, at most 64 characters; needed by every action but list. |
| `program` | `text` | none | With save: the program of the recipe as text; a program with quotes is written as a raw text r#"..."#, and a program that declares params { ... } takes values in run. |
| `description` | `text` | none | With save: one line that tells what the recipe does; list shows it. |
| `scope` | `enum(project\|account)` | with save the project; with the other actions the project and then the account | Where the recipe is kept: in the file .nurt.recipes.toml of the project or in the configuration directory of the account; a name is looked up in the project first. |
| `mode` | `enum(create\|overwrite)` | `create` | With save: create fails when the recipe exists, so a call without mode never replaces a recipe. |
| `with` | `map<any>` | none | With run: values for the parameters that the program declares with params; they are bound to the declared types. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect`, `any` |

`save` and `remove` give one `effect` record with `kind: recipe`,
`target: recipe:<name>`, `action` (`save`, `replace` or `remove`), `before`
(the previous program) and `after` with the `scope` and the `file`. `list`
and `show` give records with the fields named above. `run` gives what the
program of the recipe gives.

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `local` |
| Reversibility | `reversible` |
| Implementation | `builtin` |
| Reversibility conditions | Saving and removing change one recipe file, which the trash keeps. A run has the effects, and the reversibility, of the program of the recipe. |

| Action | Effect | Reversibility | Note |
|---|---|---|---|
| `list` | `read` | `read` |  |
| `show` | `read` | `read` |  |
| `run` | `process` | `reversible_if_preserved` | The program of the recipe replaces the call and has its own effects. |

## Examples

Save a pipeline that is written often. A program with quotes is a raw text.

```nurt example
recipe save "modified-files" description: "Paths of the files changed in the working tree." program: r#"git.status "/home/user/repo" |> select path"#
```

Show what the account and the project have saved.

```nurt example
recipe list
```

Print the program of one recipe before running it.

```nurt example
recipe show "modified-files"
```

Run a recipe. The program runs as if it had been written here.

```nurt example
recipe run "modified-files"
```

Run a program that declares `params { days: int = 30 }` with a value.

```nurt example
recipe run "old-logs" with: {days: 7}
```

Keep a recipe for every project of the account, and replace it later.

```nurt example
recipe save "disk-use" scope: account mode: overwrite program: "disks |> filter free < 10gib"
```

Delete a recipe from the account.

```nurt example
recipe remove "disk-use" scope: account
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `name` is missing, `program` is missing for `save`, the call has no base directory for the scope `project`, or `with` leaves out a parameter that the `params` declaration of the program gives no default. | Give the parameter, or save in the account with `scope: account`. |
| `E_INVALID_VALUE` | The name or the program is not valid, a recipe runs itself or a chain is deeper than 8 recipes (`problem` is `recipe_cycle` or `recipe_depth`). | Use a name of lower-case letters, digits, `-` and `_`; remove the loop with `recipe show`. |
| `E_EXISTS` | `save` of a name that exists without `mode: overwrite`. | Give `mode: overwrite` or another name. |
| `E_NOT_FOUND` | No recipe has the name; `expected` lists the names that exist. | `recipe list` shows the recipes. |
| `E_UNSUPPORTED` | `run` stands in a larger program. | Make the call the whole program. |
| `E_FORMAT` | A recipe file is not valid; the message names the file. | Correct the file or restore it with `undo`. |
| `E_CONFIG` | The engine has no configuration directory of the account. | Save in the project with `scope: project`. |
| `E_UNKNOWN_PARAM` | `with` names a parameter that the `params` declaration of the program does not have; the error lists the declaration. | Give the declared names. |
| `E_TYPE` | A value of `with` does not have the type of its parameter in the `params` declaration. | Give a value of the declared type. |
| `E_SYNTAX` | The program of the recipe does not parse; the message names the recipe and its file. | Correct the program and save it with `mode: overwrite`. |
| `E_UNKNOWN_COMMAND` | The program of the recipe names a command that the catalog does not have; the other binding errors are reported in the same way, with the recipe and its file. | Correct the program and save it with `mode: overwrite`. |

## Related

`write` saves text to a file and `read` reads it. `schedule.create` runs a
pipeline at set times, and `next` reads the rest of a shortened result. The
language page of the documentation describes `params`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
