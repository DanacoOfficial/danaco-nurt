<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/recipes.md -->
<!-- Responsibility:   Documents Recipes `nurt-recipes/1`. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.5, 2026-11-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Recipes `nurt-recipes/1`

A recipe is a program of the language kept under a name, so that a caller does
not compose the same pipeline again for every task. The command `recipe`
(`catalog/core.toml`) saves, lists, shows, runs and removes recipes. This
document defines the files in which recipes are kept, the rules of names and
lookup, and the meaning of `recipe` with `action: run`.

## 1. Files

A recipe file is a TOML document. It is written whole by the command `recipe`;
text that a person writes outside the tables of the recipes is not kept.

| Scope | File | Meaning |
|---|---|---|
| `project` | `.nurt.recipes.toml` | recipes of one project; meant to be committed with it |
| `account` | `recipes.toml` in the directory of the user file of the configuration (section 1 of `configuration.md`) | recipes of the account |

The file of the project that applies to a call is the nearest file of that
name in the base directory of the call or in one of its parents. A call that
has no such file and saves in the project creates the file next to the project
file `.nurt.toml` that applies to the call, or in the base directory when
there is none. A call without a base directory has no project: `save` with
`scope: project` fails with `E_MISSING_PARAM`, and the other actions read the
account only. An engine that reads no user file of the configuration has no
file of the account; `save` with `scope: account` then fails with `E_CONFIG`.

The file has this form:

```toml
format = "nurt-recipes/1"

[recipe.modified-files]
description = "Paths of the files changed in the working tree."
program = '''
git.status "/home/user/repo"
  |> select path
'''
```

| Key | Type | Required | Meaning |
|---|---|---|---|
| `format` | text | yes | always `nurt-recipes/1`; another value is `E_FORMAT` |
| `recipe.<name>` | table | no | one recipe |
| `recipe.<name>.program` | text | yes | the program, in any notation variant the engine reads |
| `recipe.<name>.description` | text | no | one line of at most 200 characters |

A key that the format does not define is `E_FORMAT`; the error names the
file. The writer puts the recipes in the order of their names, writes a
program of several lines as a multi-line literal string, and ends the file
with a line feed. A file larger than 4 MiB is not read (`E_LIMIT`).

## 2. Names and limits

A name has 1 to 64 characters: lower-case ASCII letters, digits, `-` and `_`,
the first a letter or a digit. A name never holds a separator of paths, a dot
or a space. A program is at most 65536 bytes and is not empty.

## 3. Lookup

A name is looked up in the file of the project and then in the file of the
account. With `scope` given only that file is searched. A recipe of the
account that a recipe of the project of the same name hides is listed with
`shadowed: true` and reached with `scope: account`. `E_NOT_FOUND` lists the
names that exist.

## 4. Journal

`save` and `remove` are operations of the journal on one file: `save` creates
the file (with the missing directories) or replaces its content, `remove`
replaces the content or, when no recipe is left, deletes the file. `undo`
restores the file as it was. `list`, `show` and `run` as such change nothing.

## 5. Running a recipe

`recipe` with `action: run` must be the whole program of a call. The engine
compiles the call, finds the recipe, compiles the program of the recipe with
the configuration and the call parameters of the call, and runs that program
in place of the call. Correction, binding, planning, approval, limits, journal
and verdict are those of a program given directly. A call that holds `recipe
run` as one stage of a larger program, inside a control construct or in the
argument of another stage is `E_UNSUPPORTED` with `problem: recipe_run_position`
and nothing runs.

A program of a recipe that is itself `recipe run` is run in turn. The chain is
limited by two rules, both `E_INVALID_VALUE` before anything runs:

| Rule | Problem |
|---|---|
| a recipe is not run while it is already in the chain | `recipe_cycle` |
| a chain has at most 8 recipes | `recipe_depth` |

An error of compiling the program of a recipe is the error of the binder or
of the parser, unchanged except that its message begins with `recipe <name>
(<scope>, <file>):` and its details hold `recipe` (`name`, `scope`, `file`);
the position is a position in the program of the recipe.

The text kept for pages and continuations of the result is the text that the
caller sent, so that `next` runs the recipe again.

### 5.1 Parameters

`with` is a map of literals. It is given to the program of the recipe as the
values of its `params { … }` declaration, as the member `params` of the
request is (section 9 of `report.md`): the names, types and missing values are
checked against the declaration before anything runs. The values reach the
binder as typed JSON, never as text of the program. A size is passed as
`<bytes>b` and a duration as `<milliseconds>ms`, which every size and duration
type reads. A program without `params` declares no parameters, so a value in
`with` is `E_UNKNOWN_PARAM`. When `with` is absent the member `params` of the
request applies to the first recipe of the chain, and the later recipes of a
chain take the `with` of the call that runs them.

### 5.2 Result

The result is the result of the program of the recipe. The first line of the
rendered text (formats `text`, `markdown` and `compact`) is the verdict of that
program, and the second line names the recipes that ran, outermost first:

```text
recipe build (project)
recipe build (project) > lint (account)
```

The report of the format `json` is the report of the program and has no such
line. The text of a continuation read by `next` has no header.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
