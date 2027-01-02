---
title: Packages (npm and npx)
order: 15
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/npm.md -->
<!-- Responsibility:   Documents the npm and npx personalities of Nurt. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-05 -->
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
| `--prefer-offline` | takes a package document from the cache at any age and asks the registry only for a missing one |
| `--prefer-online` | asks the registry whether each package document in the cache is current |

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
`EINTEGRITY`. Tarballs are kept in the cache under their SHA-512. Package
documents are kept there too: a document is used without a request for as long as
the registry allows (`max-age`), later the registry is asked whether it changed
(`ETag`). A version that a kept document lacks is looked up in a new one, and
`view` always asks the registry. Packages whose
`os`, `cpu` or `libc` (`glibc` or `musl`, told on Linux by the dynamic loader of
the system) exclude the computer are skipped when optional and refused with
`EBADPLATFORM` otherwise.

The lockfile is `package-lock.json` version 3 (`npm-shrinkwrap.json` is read
when present); the placed tree is also recorded in
`node_modules/.package-lock.json`.

## Workspaces

The field `workspaces` of the root `package.json` (a list of patterns, or an
object whose `packages` is such a list) names the folders of the workspaces: a
literal path, a path with `*` or `?` inside a segment, `**` for any depth, and
`!` in front of a pattern to remove folders. A folder with a `package.json` is a
workspace. `install` and `ci` link every workspace into the root `node_modules`
under its name, place the dependencies of all the workspaces in the root
`node_modules` (a conflicting version goes to the `node_modules` of the
workspace that needs it) and record the workspaces in `package-lock.json` as
`packages/<folder>` entries and as `link` entries. A folder that leaves the
list is never deleted. `--workspace=<name or folder>` (`-w`, repeatable) and
`--workspaces` run `run-script` and `test` in the selected workspaces, in the
order of their folders; the exit code is the first non-zero code.

## Trash and undo

`install`, `ci`, `uninstall`, `update` and `prune` of a project run as one
program `run` of Nurt with the project folder watched, so the changes of
`node_modules`, `package.json` and `package-lock.json`, the lifecycle scripts
included, are one operation of the log, and `nurt undo` restores the
files the command changed, such as `package.json` and `package-lock.json`. The
output of npm appears when the command ends. `--global`, `--dry-run` and the
commands that only read run without the trash. The
variable `NURT_NPM_TRASH=off` turns the trash off; on memory-backed volumes
such as `tmpfs` the previous content is kept in the trash of the volume of the
state directory of the account, so `nurt undo` works there too.

npm started by a program `run` of Nurt whose watched directories hold the
project (`watch`, by default the working directory of the program) makes no
entry of its own: `run` passes its watched directories in the variable
`NURT_RUN_WATCH`, and the changes are recorded once, in the entry of the run
and in its session. `run` passes the variable only when it kept the previous
content of every watched file; with `track_changes: none`, `run.preimage: off`,
a skipped automatic detection or a reached limit of the previous content, npm
makes its own entry. A project outside the watched directories is recorded by
npm as described above. With the watched directories `run` passes
`NURT_RUN_MARKER`, the path of a marker file that the run holds locked until
it ends; npm leaves its changes to the run only while the run holds that
lock, so npm started later by a process that outlived the run, or after a
crash of the run, records its own entry. Only a path of the shape that `run`
gives (`…/run-markers/<pid>-<n>.run`, a regular file) is a marker; another
value is neither locked nor removed. While npm works it holds a shared lock
on the file of the users beside the marker, and the run waits for that lock
before its last scan, up to 10 minutes, also for npm that the program left
running. The run keeps the lock until its marker is removed, so npm that
starts from the last scan on records its own entry. Only when the run stopped
waiting (the note `detection_scope`; the run removes its marker at once) does
npm still at work write a warning on the standard error: its changes after
the last scan of the run are in no entry.

The previous content of `node_modules` is not kept. A `run` that deleted or
changed paths there, for example `npm uninstall`, marks its entry irreversible
with the number of paths: `undo` restores `package.json` and
`package-lock.json`, and `npm install` installs the packages again.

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

A script of the project prints a banner on the standard output before it runs: a
blank line, `> name@version event`, the command (every line after `> `) and a
line break. `npx`, `npm exec` and the scripts of dependencies print none, and the
setting `loglevel=silent` turns the banner off.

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

The settings come, from the weakest to the strongest, from the global file
(`<prefix>/etc/npmrc`, or `--globalconfig`), the user file
(`$HOME/.npmrc`, or `--userconfig`, or `NPM_CONFIG_USERCONFIG`), the file
`.npmrc` of the project, the variables `npm_config_<key>` and the options
`--<key>=<value>`. A line is `key=value`; `;` and `#` start a comment;
`${NAME}` is replaced by the environment variable. The keys `ca`, `omit` and
`include` may stand several times in one file, also as `ca[]`; their values count
together.

| Key | Default | Effect |
|---|---|---|
| `registry` | `https://registry.npmjs.org/` | the registry |
| `@<scope>:registry` | `registry` | the registry of a scope |
| `//<host>/<path>/:_authToken` | none | the token sent as `Authorization: Bearer` to that registry |
| `//<host>/<path>/:_auth` | none | the login `user:password` in Base64, sent as `Authorization: Basic` to that registry |
| `//<host>/<path>/:username`, `//<host>/<path>/:_password` | none | the same login in two keys; the password is in Base64 |
| `_auth` | none | the login in Base64 for the registry of the key `registry`; no other registry gets it |
| `https-proxy`, `proxy` | `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` | the HTTP proxy of every request, reached with `CONNECT`; the first key that is set counts, then the first variable of the environment |
| `noproxy` | `NO_PROXY` | the hosts that are reached without the proxy, separated by commas; a name covers its subdomains, `*` covers every host |
| `strict-ssl` | `true` | `false` accepts any certificate of the registry |
| `cafile`, `ca` | the built-in authorities | the authorities that are trusted instead: a PEM file, or PEM text with `\n` for the line breaks |
| `maxsockets` | `15` | the requests to the registry at the same time |
| `fetch-timeout` | `300000` | the longest request in milliseconds; `0` sets no limit |
| `fetch-retries` | `2` | how often a failed request is repeated |
| `fetch-retry-mintimeout`, `fetch-retry-maxtimeout` | `500`, `60000` | the pause before the first repetition and the longest pause in milliseconds |
| `before` | none | a date such as `2026-12-31`: later versions are not taken, and a tag on a later version stands for the highest version up to it |
| `cache` | `$HOME/.npm/_nurt` | the cache of tarballs, of package documents, of npx packages and of the links |
| `prefix` | `$HOME/.npm-global` | the target of `--global` |
| `save-exact` | `false` | records exact versions |
| `save-prefix` | `^` | the prefix of a recorded version |
| `ignore-scripts` | `false` | runs no lifecycle scripts |
| `omit` | none | `dev`, `optional` |
| `include` | none | `dev`, `optional`: keeps what `omit`, `--production` or `NODE_ENV=production` leaves out |
| `engine-strict` | `false` | ends the installation when the project or a package that is not optional needs another Node.js or npm by its field `engines`; without the key npm prints a warning, and `--force` skips the check |
| `legacy-peer-deps` | `false` | does not install peer dependencies |
| `script-shell` | the system shell | the shell of the scripts |
| `audit-level` | `info` | the lowest severity that makes `audit` fail |

`config list` hides the values of keys with `_auth` and `_password`, and the
password in the address of a proxy.

`fund`, `audit` and `progress` are accepted and have no effect: `install` prints
no requests for funding, runs no audit and shows no progress bar. `always-auth`
has no effect either, as in npm since version 7: a login always goes to its own
registry. An address that begins with `socks` is not supported as a proxy.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | success |
| 1 | a failure, with a message `npm error ...` on the error stream; `ls` with missing or invalid dependencies; `outdated` with outdated packages; `audit` with advisories at or above `audit-level` |
| other | the exit code of the script or command run by `run`, `test`, `exec`, `npx` |

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
