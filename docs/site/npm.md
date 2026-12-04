---
title: Packages (npm and npx)
order: 15
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/npm.md -->
<!-- Responsibility:   Documents the npm and npx personalities of Nurt. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.7, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Packages (npm and npx)

The `npm` and `npx` personalities of the executable install and run packages of
the npm registry without an installed Node.js. A personality is selected by the
name under which the executable starts (`npm`, `npx`), by the environment
variable `NURT_PERSONALITY=npm` or `NURT_PERSONALITY=npx`, or by the
subcommands `nurt npm` and `nurt npx`. `npm --version` prints `10.9.2`, the npm
release whose behavior the commands follow.

## Commands

| Command | Aliases | Effect |
|---|---|---|
| `install [<spec>...]` | `i`, `add` | installs the dependencies of `package.json`, or adds the packages to it |
| `ci` | `clean-install` | removes `node_modules` and installs exactly `package-lock.json`; fails when the lockfile and `package.json` differ |
| `uninstall <name>...` | `rm`, `remove`, `un` | removes the packages from `package.json` and `node_modules` |
| `update [<name>...]` | `up` | moves the packages to the newest versions their ranges allow |
| `run-script [<name> [<args>...]]` | `run` | runs a script with its `pre` and `post` scripts; without a name lists the scripts |
| `test`, `start`, `stop`, `restart` | `t` | runs the script of the same name; `start` without a script runs `node server.js` |
| `exec <command> [<args>...]` | `x` | runs an executable of the project, or fetches the package into the cache and runs it |
| `init [<initializer>]` | `create` | writes `package.json`; `init <name>` runs the package `create-<name>` |
| `view <spec> [<field>...]` | `info`, `show` | shows a package of the registry; `--json` prints JSON |
| `config get\|set\|delete\|list` | `c` | reads and writes `.npmrc`; `--location project` writes the file of the project |
| `pack [--dry-run]` | | writes `<name>-<version>.tgz` of the package |
| `version [<new>\|major\|minor\|patch\|premajor\|preminor\|prepatch\|prerelease]` | | raises the version in `package.json` and `package-lock.json`; in a git repository commits and tags `v<version>` |
| `ls [<name>...]` | `list` | prints the tree; `--all`, `--depth <n>`, `--json` |
| `outdated` | | lists the dependencies with newer versions |
| `audit` | | sends the versions of the lockfile to the advisory service of the registry; `--json`, `--audit-level <level>` |
| `prune` | | removes the packages that are not in the tree |
| `root`, `bin`, `prefix` | | prints the folder of `node_modules`, of the executables, of the project |

`npx <command> [<args>...]` equals `npm exec`: the options before the command
belong to npx (`--yes`, `-p <package>`, `-c <text>`), every word after the
command belongs to the command.

## Installation

| Option | Effect |
|---|---|
| `-D`, `--save-dev` | records the packages in `devDependencies` |
| `-O`, `--save-optional` | records the packages in `optionalDependencies` |
| `-E`, `--save-exact` | records the exact version instead of `^<version>` |
| `--no-save` | installs without changing `package.json` |
| `-g`, `--global` | installs into the prefix: the packages into `<prefix>/lib/node_modules` (Windows: `<prefix>\node_modules`), the executables into `<prefix>/bin` (Windows: `<prefix>`) |
| `--omit=dev`, `--production` | leaves the development dependencies out; `NODE_ENV=production` does the same |
| `--omit=optional` | leaves the optional dependencies out |
| `--ignore-scripts` | runs no lifecycle scripts |
| `--offline` | uses only the cache and local files |

A specifier is `name`, `name@<range>`, `name@<tag>`, `@scope/name@<range>`,
`alias@npm:name@<range>`, a folder (`./lib`, `file:../lib`, linked into
`node_modules`), a tarball file (`./pkg.tgz`) or a tarball URL.

The tree is resolved breadth first. A dependency already visible from the
dependent package is reused when its version satisfies the range; a missing one
is placed in the root `node_modules`; a conflicting one is nested in the
`node_modules` of the dependent package. Required peer dependencies are
installed; optional ones are not. The versions of an existing lockfile are kept
when they satisfy the ranges. A lockfile that matches `package.json` is
installed without asking the registry for package documents.

Every tarball is checked against its `integrity` (SHA-512, SHA-384, SHA-256 or
SHA-1) before it is unpacked; a mismatch stops the installation with
`EINTEGRITY`. Tarballs are kept in the cache under their SHA-512. Packages whose
`os` or `cpu` exclude the computer are skipped when optional and refused with
`EBADPLATFORM` otherwise.

The lockfile is `package-lock.json` version 3 (`npm-shrinkwrap.json` is read
when present); the placed tree is also recorded in
`node_modules/.package-lock.json`.

## Journal and undo

`install`, `ci`, `uninstall`, `update` and `prune` of a project run as one
program `run` of Nurt with the project folder watched, so the changes of
`node_modules`, `package.json` and `package-lock.json`, the lifecycle scripts
included, are one operation of the journal. In this release `nurt undo`
restores the files that existed before the command, such as `package.json`,
but does not remove the files the command created, such as new packages in
`node_modules`; this is a known issue of 0.1.7. The output of npm appears when
the command ends. `--global`,
`--dry-run` and the commands that only read run without the journal. The
variable `NURT_NPM_JOURNAL=off` turns the journal off; the journal is inactive
on memory-backed volumes such as `tmpfs`, where the changes are reported as
irreversible.

## Executables and scripts

The executables of a package (`bin`, or the files of `directories.bin`) are
linked into the `.bin` folder of the `node_modules` that holds the package: a
symbolic link on Unix, the shims `<name>.cmd`, `<name>.ps1` and `<name>` on
Windows. A shim starts the interpreter named by the first line `#!` of the
file.

The scripts `preinstall`, `install` and `postinstall` of the packages run after
unpacking, from the deepest package to the root. `npm install` without
arguments and `npm ci` run the scripts `preinstall`, `install`, `postinstall`,
`prepare` of the project. A package with `binding.gyp` and no install script
gets a warning: native addons are built by `node-gyp`, which is not part of
Nurt.

A script runs in the folder of its package through `/bin/sh -c` on Unix and
`%ComSpec% /d /s /c` on Windows; the setting `script-shell` names another
shell, and the shell of Nurt is used when neither exists. `PATH` starts with the
`node_modules/.bin` folders of the package and of every folder above it and ends
with links named `node`, `npm`, `npx` and `sh` to the executable, so a script
calls `node` on a computer without Node.js while an installed Node.js wins. The
variables are those of npm:

| Variable | Value |
|---|---|
| `npm_lifecycle_event` | the name of the script |
| `npm_lifecycle_script` | the text of the script |
| `npm_package_name`, `npm_package_version` | the name and version of the package |
| `npm_package_json` | the path of `package.json` |
| `npm_command` | the npm command (`install`, `run-script`) |
| `npm_config_user_agent` | `npm/10.9.2 node/v22.12.0 <os> <arch> nurt/<version>` |
| `npm_execpath` | the path of the executable |
| `npm_node_execpath`, `NODE` | the path of the `node` link |
| `INIT_CWD` | the folder npm started in |

## Configuration

The settings come, from the weakest to the strongest, from the user file
(`$HOME/.npmrc`, or `--userconfig`, or `NPM_CONFIG_USERCONFIG`), the file
`.npmrc` of the project, the variables `npm_config_<key>` and the options
`--<key>=<value>`. A line is `key=value`; `;` and `#` start a comment;
`${NAME}` is replaced by the environment variable.

| Key | Default | Effect |
|---|---|---|
| `registry` | `https://registry.npmjs.org/` | the registry |
| `@<scope>:registry` | `registry` | the registry of a scope |
| `//<host>/<path>/:_authToken` | none | the token sent as `Authorization: Bearer` to that registry |
| `cache` | `$HOME/.npm/_nurt` | the cache of tarballs, of npx packages and of the links |
| `prefix` | `$HOME/.npm-global` | the target of `--global` |
| `save-exact` | `false` | records exact versions |
| `save-prefix` | `^` | the prefix of a recorded version |
| `ignore-scripts` | `false` | runs no lifecycle scripts |
| `omit` | none | `dev`, `optional` |
| `script-shell` | the system shell | the shell of the scripts |
| `audit-level` | `info` | the lowest severity that makes `audit` fail |

`config list` hides the values of keys with `_auth`.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | success |
| 1 | a failure, with a message `npm error ...` on the error stream; `ls` with missing or invalid dependencies; `outdated` with outdated packages; `audit` with advisories at or above `audit-level` |
| other | the exit code of the script or command run by `run`, `test`, `exec`, `npx` |

## Not supported

Git dependencies (`github:user/repo`, `git+https://...`), workspaces,
`publish`, `login` and native addons built with `node-gyp`. A git dependency
stops the installation with a message that names it.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
