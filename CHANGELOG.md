<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           CHANGELOG.md -->
<!-- Responsibility:   Release notes of Danaco Nurt: the notable changes of every version in the Keep a Changelog format. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Changelog

All notable changes to Danaco Nurt are documented in this file.

The format is based on [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/),
and the project adheres to [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html).
The language, the syntax tree, the command catalog and the C interface carry
their own version numbers, described in the specification.

## [Unreleased]

## [0.1.18] - 2027-01-02

### Added

- A service for elevated rights on Windows. `nurt service install --elevation` installs the
  service `NurtElevation`, after which a call with `privilege: elevated` and an approval
  runs with the rights of an administrator without the window of User Account Control. The
  service runs only the programs of the accounts named at the installation, with the
  elevated token of the same account, and it is not installed unless this command is
  given. `nurt service uninstall --elevation` removes it.
- `nurt serve --socket <address>` serves the protocol `nurt-rpc/1` on a Unix domain socket,
  or on a named pipe on Windows, to several clients at once. Until now the option ended with
  an error.
- `remote.exec` and `remote.run` log in to WinRM with the Kerberos ticket of the account
  (`auth: kerberos`) on Linux, macOS and Windows, and reach a host over HTTP on port 5985
  with `tls: false`. The messages over HTTP are encrypted with the keys of the login; a
  login that gives no keys, `auth: basic`, is refused without TLS. The remoting of
  `nurt pwsh` uses the same connection.
- A program that uses `libnurt` loads the extensions of a directory with `nurt_ext_load` and
  lists them with `nurt_ext_list`; the commands of the extension belong to that engine only.
- Every release publishes the container images `nurt`, `nurt-ci` and `nurt-devcontainer` for
  amd64 and arm64 and a changed Feature of development containers.
- Configuration keys for limits that were fixed: `sql.lock_timeout` (wait for a locked table
  of PostgreSQL or MySQL, 15 seconds), `sql.copy_max` (largest table that `db.sql` copies for
  `undo`, 256 MiB), and `container.image_copy_max`, `container.volume_copy_max` and
  `container.volume_stream_max` (largest image and volume that a removal copies). The
  defaults are the former values.

### Changed

- The copyright notice of the files, of `nurt --version`, of the session banner, of
  the installers and of the packages names Dariusz Naharnowicz @Danaco Group as
  the holder of the copyright. "Danaco Group" is a trade designation and not a separate legal entity.
- Danaco Holding Group Sp. z o.o. is the licensor towards the users, under a licence
  from the owner of the copyright (Dariusz Naharnowicz @Danaco Group) that includes the
  right to grant further licences. The license defines the Owner, the Licensor and
  "Danaco": rights of ownership stay with the owner, obligations and liability with the
  licensor. The company is also the maintainer and the publisher of the packages and
  images, answers for security and is the controller of the data of the site.
- A draft of the license agreement between the owner and the company is kept in
  `docs/legal/`; it is internal and is excluded from the public repository.
- The names "Danaco Nurt", "Danaco" and "Danaco Group" and the marks of the product
  belong to Dariusz Naharnowicz. The notice file, the naming conventions, the site, the
  brand book (rewritten in all three editions) and the design mockups no longer name
  Danaco Holding Group Sp. z o.o. as the owner of the name or the marks; the subject and
  the issuer of the code signing certificate keep their names.
- A program of several lines ends `nurt` with the exit code of the program that its last
  line ran, as a program of one line does. Until now `nurt` ended with 0, so a script
  that called it did not see the failure.
- `nurt -c "<text>"` runs a text of bash, such as an array, a function, `trap` or a
  here-document, with the interpreter of `nurt bash` on Linux and macOS, also when
  `nurt` is the login shell. Until now such a text ended with `E_SHCOMPAT_PENDING`; the
  code is removed.
- The releases contain the HTTP transport of the MCP server: `nurt mcp --http`
  answered "not available in this build", although the documentation described it.
- The manifests of winget use the schema 1.28.0, which the repository of winget requires.
  Every release submits them again, and it brings the open request for an earlier
  version to the new one, so that the review goes on.

### Fixed

- `limits.threads` (`NURT_THREADS`) also limits the threads of the log and of the trash, which
  used up to eight threads whatever the setting.
- `sandbox.changes` and `sandbox.commit` show at most `report.diff_max_hunks` hunks of a file,
  like every other command; the limit was fixed at 50.
- `nurt npm` reads `maxsockets`, `fetch-timeout`, `fetch-retries`, `fetch-retry-mintimeout` and
  `fetch-retry-maxtimeout`. The specification named them, but the program used fixed values.
- `nurt npm` also reads the other settings that the specification names: the proxy
  (`https-proxy`, `proxy`, `noproxy`), the certificates (`strict-ssl`, `cafile`, `ca`), the
  logins `_auth` and `username` with `_password`, `engine-strict`, `before`, `include`, and the
  global file `<prefix>/etc/npmrc`. Until now they had no effect and no message said so.
  `config list` hides passwords, and a token is no longer sent to a host whose name only
  begins with the name of its registry.
- `task` no longer skips tests in a large project. The survey ended without a message after
  4000 directories or eight levels, and the choice of the tests after 8000 files, so tests
  that a change affected could be missing. The limits are 50000 directories and 20000 source
  files of one part, any depth is read, and beyond a limit every test runs and the result
  says so in the new field `unread` or in the reason.
  - The result of a call that ended in the background is given once. An answer that came at
    the moment when the result was kept took it from its file, and the next answer gave it
    again from memory.
  - The Feature of development containers recommends the extension `DanacoOfficial.nurt`; the
  published version 1.0.0 named an extension that does not exist.
- The commands of an extension run in a program: `nurt ext install` added them to the
  catalog, but a program that named one ended with `E_UNKNOWN_COMMAND`.
- A program without `cwd` that runs with elevated rights starts in the directory of the
  call with every backend, as it does with `sudo`.
- A refusal of the other host in `remote.exec` and `remote.run` no longer suggests
  `privilege: elevated`: the rights on this computer do not change the answer of the host.
- A signal such as SIGTERM that reaches another thread of `nurt serve` ends the server in
  order instead of killing the process.
- The documentation no longer describes the configuration key `privilege.group` as a check:
  the key is read and has no effect.
- A function reads the value of a result of `evaluate`: after `let x = evaluate "abc"`,
  `upper(@x)` ended with `E_TYPE`, `contains(@x, "b")` was `false` and `len(@x)` was `1`.
  The translations of `${x%c}`, `${x^^}`, `${x/b/Z}` and the like failed for this reason.
- The build of a release stops when a program or a library for Linux or Windows depends on
  a library that a clean system lacks. The documentation described the check, but the
  build did not run it, and it did not read files of Windows.
- The package of Chocolatey has an icon, and the link to its source opens.
- The documentation and the site list the channels of distribution as they are, with
  Chocolatey, Scoop, Homebrew and dnf.
- **`sandbox: true` holds for a pipe and for a redirection.** `run line: "a | b"`, a list
  of commands, and the parameters `stdout`, `stderr` and `tee` ignored `sandbox` without a
  word and changed the real files. The programs of a pipe now run in one layer, and the
  files that receive their output are changes of that layer. A chain
  `run [...] sandbox: true |> run [...] input: stdin`, which was refused, runs in the
  layer as well.
- The layer of a run can be named in the next step: `sandbox.commit @r.sandbox` after
  `let r = run [...] sandbox: true` in a block of `steps`, and
  `run [...] sandbox: true |> select sandbox`, ended with `E_UNKNOWN_FIELD`.
- A layer committed inside `steps`, another construct or a function is `committed`. Its
  changes reached the system, but `sandbox.list` kept it as `pending`.
- `nurt pwsh` passes over the files beside the directories that a wildcard matches:
  `Get-ChildItem C:\Users\*\Documents` ended with `E_IO` at `desktop.ini`. A path below a
  file, such as `Test-Path a.txt\b`, is a path that does not exist.

## [0.1.17] - 2027-01-01

### Added

- `nurt undo` takes back a JavaScript program that ran with `nurt node`, on Linux
  and macOS: the files that it changed itself, and those changed by a program for
  which it waited. The work of other programs in the directory stays.
  `NURT_NODE_UNDO=off` turns the record off.

### Changed

- `db.sql` asks before it does what `undo` cannot take back: a statement that no copy
  covers, such as `DROP TABLE`, ends with `E_APPROVAL_REQUIRED` and runs only with
  `approve: true` (`--approve`). Until now it ran, and the result said afterwards
  that it was irreversible.
- The links `bash`, `sh` and `node` to `nurt`, which the installation creates, are
  recorded as `nurt bash`, `nurt sh` and `nurt node` are. When `/bin/sh` or
  `/bin/bash` itself is `nurt`, its scripts are recorded only with
  `NURT_SHELL_TRASH=on`.
- The programs that a recorded script starts receive the variable
  `NURT_RUN_WATCH`, so that a script in a script is one entry of the log.
- `nurt pwsh` writes numbers and dates in the language of the system, as
  PowerShell does: `3,14` and `czwartek, 5 marca 2026` on a Polish system. Until
  now most of them were in the form of the United States. `NURT_PWSH_CULTURE=en-US`
  gives that form on every system. The interpreter knows 235 cultures; until now
  it knew five.
- The installation on Windows no longer makes `sh.exe` and `bash.exe`, and an
  update removes them. The Windows build has no interpreter of bash, so the names
  only hid the bash of Git for Windows and WSL. The documentation says that
  `nurt bash` and `nurt sh` run on Linux and macOS.
- `help`, `--help` and `--version` of `nurt bash` print texts written for Nurt. The
  first line of `--version` still holds `GNU bash, version 5.3.9(1)-release`, as the
  version that the interpreter is compatible with, because scripts look for it.

### Fixed

- An update with the Windows setup keeps the earlier version in `backup` again, so
  that it can be restored, and leaves no stale files of it. The setup of 0.1.16 took
  the folder `openssl` beside `nurt.exe` for a file of another program.
- `nurt pwsh` no longer hangs on `2>&1`, `*>&1` and the like after a function or a
  script block, and `*>$null` after them no longer fails. With `> file 2>&1` the
  errors go to the file.
- `nurt pwsh` shows a number with 15 digits, as PowerShell does: `0.1 + 0.2` is
  `0.3`. In tables a number with a fraction has the number of digits of the
  culture, a list shows its first four items, and a time span has its view.
- Formats of numbers in `nurt pwsh` round as .NET does (`(2.5).ToString("F0")` is
  `2`), and `Trim("a", "b")` takes every given character.
- `Get-Date` in `nurt pwsh` has the formats `FileDate` and `FileDateTime`, the
  specifiers `%V` and `%G` of `-UFormat`, and `-DisplayHint`; `-UseCulture` of the
  CSV cmdlets takes the list separator of the culture.
- `Get-ChildItem` in `nurt pwsh` shows the table of a directory instead of a list
  of thirty properties for every file. Processes, services, commands, variables,
  drives, groups, file hashes and found lines have the tables of PowerShell too. A
  file in a text is its path, and `-is [IO.FileInfo]` is true.
- `nurt pwsh` has `Clear-Host`, on Windows `mkdir`, and the aliases `gi`, `cls`,
  `ipcsv`, `epcsv`, `gcb`, `scb`, `gerr`, `nmo` and `oh`.
- `nurt pwsh` reads, writes and shows registry keys and values whose names hold
  `%`; until now the name was taken for an escaped one and shown as `%25`.
- `undo` of a script that ran with `nurt bash` or `nurt sh` takes back `git reset`,
  `git commit`, `git checkout` and the like with the branch and the index. Until now
  only the files came back, and the branch stayed where the script had moved it.
- `http.request` reads a script that a server sends as `application/x-shellscript`
  or `application/octet-stream`; until now it failed with `E_BINARY`.
- `rg`, `grep` and `git grep` that find nothing no longer stop the lines after them:
  their exit code 1 is an answer. An error of the search still stops the program.
- `undo` without a number no longer takes back an earlier change after a program
  or a script (`run`, `nurt bash`, `nurt node` and the other interpreters) that has
  no entry in the log. It fails with `E_LOG_NOOP`, names the program and gives the
  earlier change by its number.

## [0.1.16] - 2026-12-31

### Added

- The command `task` carries out a whole task in one call: it makes the changes,
  installs, builds and tests the project, finds the cause of a failure, applies
  the repairs that are safe and commits only its own files. The answer says how it
  ended, with the cause and one next command after a failure and one command that
  takes everything back. Nurt knows Node.js, Python, Go, Rust, PHP, Java, .NET,
  Ruby, make and CMake projects and 148 causes of failures.
- Packages for apt, dnf, Homebrew, Scoop, npm, PyPI, NuGet, Maven Central, Go,
  Chocolatey, the Visual Studio Marketplace, Open VSX and the registry of MCP
  servers. Every release builds and publishes them; Chocolatey and winget accept a
  package after a review. The public key of the release is at
  `https://nurt.danaco-group.pl/danaco-nurt.asc`.
- Two films: a script of an AI agent in a sandbox, and the installation with the
  first commands in the notation of bash and PowerShell.
- `find ... |> replace` and `find ... |> info`.
- `git.log limit:` is the same as `count:`.
- `git.blame "/repo" "src/main.rs"` names the repository first, as the other
  commands of the group do; a path of the file alone works as before.
- The first line of a result says `verified` when a `verify` ran and passed; the
  JSON report has the field `verified`.
- `undo` and `redo` take back the changes of PostgreSQL, MariaDB and MySQL
  databases (`db.sql`, `db.restore`, `db.query`), of containers of Docker and
  Podman (`container`) and pushes over HTTP and SSH. They run the program that a
  call of `run` or `http.request` names with `inverse`. The result says before the
  call what can be undone.
- The removal of a volume of Docker is undone also for an account that cannot read
  the directory of the volume: the runtime gives and takes the content. The undo
  of databases and containers is checked on running services: Docker 26, MySQL
  8.4 and 9.1, MariaDB 11.4 and PostgreSQL 17.
- `preview` of `sql` on a SQLite file shows the rows that would change.
- New commands `container` (start, stop, run and remove containers, volumes and
  images of Docker or Podman, and give removed ones back), `db.sql`, `db.query`
  and `db.restore` (PostgreSQL, MariaDB and MySQL). The catalog has 242 commands.
- The note `inverse_kept` of the report says that the engine kept an operation
  that undoes an effect outside the file system.
- A session that wrote absolute paths under one directory in three calls in a row
  is offered `session base` once.
- The interactive session suggests lines from the history, completes commands,
  parameters, paths and the arguments of git, cargo, npm, docker, ssh and other
  programs with their meaning, names the word that was meant after a misspelled
  one and shows the exit code of a failed line. New are `cd -`, `~`, `pwd` and
  `Ctrl-_`.
- `nurt npm` supports workspaces, the field `libc`, `--prefer-online` and
  `--prefer-offline`.
- `nurt bash` and `nurt sh` record a script, or a line of `-c`, as one entry of the
  log by default, and one `nurt undo` takes back the files that it changed.
  `NURT_SHELL_TRASH=off` or `run.shell_undo = false` turns this off;
  `NURT_SHELL_WATCH` names more directories to watch, and
  `NURT_SHELL_SETTLE_MS` is the longest wait for background programs at the end
  of a script.
- `nurt node` loads native modules that call libuv directly: `sqlite3` and
  `sodium-native` give the results of Node.js on Linux x64. `re2`, which calls V8,
  does as well.
- `nurt bash` and `nurt sh` run 102 of the 103 real scripts of the compatibility
  set unchanged (`tests/compat/shell`).
- The benchmark of whole projects (`bench/projects`): an agent gets goals in the
  words of a client, builds a website or a program from nothing, changes it, takes
  parts back and restores lost files; only the state of the project is judged.
- Benchmark protocol 2.0.0: the main measure is the set of 60 complex tasks;
  results of 1.0.0 are not pooled with it.
- Measurements that anyone can repeat: 60 whole tasks and 16 mistakes with the
  way back (`bench/complex`), 361 npm packages and 26 projects
  (`tests/compat/npm`), the scripts of bash and sh, the translation of
  `nurt migrate` and the interactive session against fish and nushell.
- The edition 0.1.16 of the identity book, in English and Polish, with the
  interface, motion and the films.
- `nurt migrate` translates whole bash scripts that depend on values known only
  when they run: variables, functions, `cd`, `$(...)`, `$?`, `set -e`, arrays,
  loops and arguments. It translates all 273 scripts of the test corpus (93
  before), 246 of them without the built-in interpreter; in the other 27 the
  report names each statement that the interpreter runs. 116 scripts that are run
  by bash and by the translation end in the same state, except one documented
  difference.
- `nurt npm` places packages in `node_modules` as npm does, and Next.js, pnpm and
  tsx run in `nurt node`. Of 350 compared packages 341 (97.4 %) give the same exit
  codes, output, tree and lockfile as Node.js with npm (288 before), and 23 of 24
  projects (11 before).
- The website has instructions for editors and agents.
- The website has a page for producers who want Nurt in their product, a contact
  form, and a subscription to messages about new releases.

### Changed

- One call takes a whole task: a program may have several lines that change files
  or run programs, and every line has its own trash entry. Before, such a program
  was refused without `script: true`; `script: false` keeps that behaviour. The
  description of the tool advises it.
- The text of a result shows less of a difference: one line of context, at most 40
  lines, and only the list of files for `undo` and `redo`. `diff: unified`,
  `diff_context` and the verbosity `detailed` show the whole; JSON is unchanged.
- `exit exit_code` after `A ||` ends a program with the exit code of `A`.
- `nurt migrate` refuses a statement that reads what a refused statement would
  have set: a variable, the directory, an argument or a function. `set -e` ends
  the program with the exit code of the command.
- A shell ended by a signal returns 128 and the number of the signal; the messages
  of `nurt sh` follow dash, and the line numbers of redirections and of commands
  of many lines follow bash.
- `nurt node` refuses a signal that it cannot watch with an error instead of a
  panic.
- The git commands leave the files of `.git` out of the text of a result.
- Every start of the program reads only the beginning of the kept results of
  earlier programs; before, it read them whole, so a start became slower with the
  number and the size of the results of the last hour.
- `git.commit` without `staged`, `all` and `paths` commits the index, as
  `git commit` does.
- `git.init` creates the missing parent directories.
- `run` does not scan the temporary directory, or another directory that every
  account may write to, when the system does not name the writer of a file: the
  two scans took seconds and their result was not used. The paths that the call
  names are still tracked, and so are the directories below `/tmp`. A run whose
  working directory is `/tmp` itself therefore records less than in 0.1.15; the
  report says so.
- A recorded script says on the standard error when its changes, or a part of them,
  are not recorded.
- `edit` takes `old` and `new`, `old_string` and `new_string`, `old_str` and
  `new_str`, `search` and `replacement` for `replace` and
  `with`, `find` with `replace`, and its changes without the name `changes:`.
- `inverse` of `run` and `http.request` inside a block or given as a computed value
  is an error; it was left out without a word. The report calls a program
  reversible only when every call with an effect outside the file system has its
  `inverse`.
- Columns of long paths of similar length are aligned in the tables.
- Commas between arguments, as in `select path, size`, are not reported as a
  correction in the text of a result.
- `run` adds about 10 ms instead of about 250 ms in a small repository. In a
  directory of 1000 files it adds about 0.25 s
  instead of about 1.2 s.
- Answers are shorter: corrections of form are not listed, a complete page
  gives its count once, and tables leave out the fields that only a program needs.
- `help skill: "bash-migration"` is divided into chapters.
- `git.commit amend: true` names the staged files that an amend of the message
  leaves out.
- `nurt npm` puts the optional packages of other platforms in the lockfile, renames
  `.gitignore` of packages as npm does and prints the banner of a script of the
  project (`> name@version event`).
- `nurt npm` writes no package outside the project when a lockfile names such a
  place, refuses a package that unpacks to more than 2 GiB, and asks the registry
  again for a damaged document of the cache.
- `nurt npm` keeps the package documents in the cache and reads them in parallel;
  an installation is faster than with npm in every measured case.
- `nurt migrate` follows assignments, `cd` and functions of a bash script and
  refuses what it cannot translate faithfully.

### Fixed

- The URL of a database may ask for an encrypted connection (`sslmode`, `ssl-mode`,
  the files of the certificates), and the client gets it; a parameter about the
  encryption that is not known is an error.
- The copy that `preview` of `sql` makes is readable only by its owner.
- Copyright notices and the licence name Dariusz Naharnowicz as the holder of
  the rights in Danaco Nurt and as the licensor; the company remains the
  publisher of the releases.
- The license, the notice and the public descriptions name 0.1.14 as the last
  version under the Apache License 2.0; the files of 0.1.15 named 0.1.15.
- A program that `fg` continues right after `Ctrl-Z` on Linux and macOS keeps
  the terminal; a stop seen before the continue could take it away.
- The last output of a program on a terminal is shown also when the program ends
  right after it writes; Linux could report the end of the terminal first.
- `run` in `/tmp`, or in another directory that every account may write to, no
  longer records the files of other processes as changes of the program, so
  `undo` never touches them. The report says how many changes it left out.
- A call that names neither `diff` nor `diff_context` gets the short differences
  (one line of context, at most 40 lines, none for `undo` and `redo`), so a long
  change no longer pushes the results of the later statements of a program out
  of the response.
- The same mistake repeated in a program counts once against the budget of
  corrections; `output: count` in five searches after a change stopped it with
  `E_AMBIGUOUS`.
- `size < 1000` in a condition compares bytes and the result names the
  correction; it ended with `E_TYPE`. The error of `info` with `glob:` names
  the program that works, `find ... glob: ... |> info`.
- `find ... |> read` leaves binary files out and says how many it left out.
- `undo` makes a named pipe again that a program removed.
- `find "/a" "/b"` searches both directories; the second one was read as a
  pattern and nothing was found. An absolute pattern is an error.
- Calls that append to the same file at the same time all succeed; most of
  them ended with `E_STALE`.
- A switch such as `/c` in the command of `run` is not taken for a directory on
  Linux and macOS.
- `http.serve` gives source code and configuration files as text.
- The result of a job in the background is not written a second time when
  `jobs` has already given it.
- `Add-Type` of `nurt pwsh` finds a .NET SDK that `dotnet` on the `PATH` starts
  through a script.
- The help of `next` names the unit of the count.
- `search ... |> assert count: 4 |> replace` stops before the change when the
  four lines hold more than four matches; it made all the replacements.
- `next` after a page read with a cursor gives what follows the page; it gave
  the same records again, and the page stated an old position.
- `"{label(@i)}"` with a function of the program or of expressions is an error
  that says how to insert the result; the text was written as it stands.
- `session.changes` does not count programs that changed no file as expired
  operations, and says that the changes of the expired ones are not listed.
- `nurt migrate` writes the path of the file in the tests of a loop
  (`[ -s "$f" ]`) and compares the size with `0b`; the translated program ended
  with `E_INTERNAL` or `E_TYPE`. `exists`
  takes the record of a file as well as its path.
- The `fix` of `E_GIT_DIRTY` names the root of the repository in `git.switch`,
  `git.merge`, `git.rebase` and `git.pull`; it named `"."` or a path that ended
  with `/.`.
- The `fix` of `E_GIT_NOTHING_TO_COMMIT` keeps `sign_off`, `trailers`,
  `author`, `hooks`, `sign` and `exclude` of the call.
- The first line of `project.check` gives the number for `undo` when the format
  step rewrote files.
- `search mode: syntax` reads the header of a Python statement,
  `def $NAME($A, $B):`, as the statement with any body, and a syntax search
  without a match says how a pattern is written.
- A sentence with several meanings is `E_AMBIGUOUS` with its programs; it was
  reported as an unknown command.
- Two commands joined with `|>`, such as `write` and `git.commit`, offer one
  `steps` block as the `fix`.
- A server returns the memory that a large call freed to the system on Linux.
- `sandbox.commit` resolves the relative paths of `paths` and `exclude` against
  the base directory; `paths: ["app.conf"]` chose nothing and gave no error.
- `Tab` and the colours of the interactive session work; in 0.1.15 the session
  knew the names of the groups instead of the commands.
- A full-screen program such as `less` or `vim` draws its screen again after
  `Ctrl-Z` and `fg`.
- The copies that `run` makes before a program starts leave the log when the
  program did not change the files. They stayed there, and the first `undo` after
  a start could take several seconds.
- `run` keeps the previous content of more files of a large directory for `undo`:
  it ended its time with flushes of single files to the disk.
- A `run` that ends with an exit code other than 0 stops the lines after it, as
  the description of the tool says; they ran. The program goes on when the line
  ends with `|> assert exit_code: ..` or a later line reads `exit_code`.
  Scripts of `nurt migrate` without `set -e` go on as in the shell.
- `undo` without a number after a change that changed nothing is `E_LOG_NOOP`
  whose `fix` undoes the earlier change by its number; it undid that change.
- `each` with many iterations takes a time in proportion to their number: the
  entry of the trash was written again as a whole in every iteration. The same
  holds for `steps` with many lines.
- The format `json` gives the records of every line of a program to a host that
  shows only the text or the report, such as a server of the Model Context
  Protocol; they were in `reports` alone.
- `${f.path}` in a path is an error that names `{@f.path}`; a file with that
  literal name was made.
- `stop "build"` names the running job with that label in its `fix`, not a
  service, and the program fails when there is none.
- `archive.create` makes the missing directories of the archive; a file or a
  dangling link in their place is named in the error.
- `replace ... |> count` and the count after any other change give the number of
  changed targets, as `assert count:` does; it was 1.
- The records of `git.log` have `message` also when it is only the title, and
  `refs` names `origin/HEAD` and not its target twice.
- A conflict of `undo` on a file of an SQLite database offers no ready program
  and says that the later rows would be lost.
- `max_results` and `head_limit` of other tools give the program with `first` as
  the `fix`, `dst` is `to` of `copy` and `move`, and `title` and `sha` of a
  commit are its `subject` and `id`.
- `git.log` without `count` has the note `limit_reached` when older commits
  remain; the list ended after 20 commits without a word.
- An argument without a place whose parameter is required is named in the `fix`:
  `replace "a" "b" "/f"` gives `replace "a" "b" in: "/f"`.
- `test.run`, `project.check` and `task` stop the lines after them when the
  tests fail or the goal is not reached, as a failed `run` does.
- `git.diff` shows a commit that is checked out in a submodule.
- `git.stash action: show` gives the hunks of the entry; it gave the entry alone.
- `git.commit all: true` refuses a file that still has the markers of a
  conflict; it committed them and ended the merge.
- `write "/f"` without a text refuses a file that has content; it emptied it.
  `write "/f" ""` empties the file.
- `write "/d/new/" "x"` and `copy "/f" "/d/new/"` name a directory that does not
  exist and are refused; a file `new` was made.
- `timeout: "5s"` is read as `timeout: 5s`; it was an internal error.
- A server returns its free memory shortly after each call and each background
  job; a large result stayed in memory until the next call.
- The kept full text of a script has every line of every pipeline; each one was
  cut to `budget_chars` before.
- The `fix` of `create "/d" "directory"` creates a directory and not a file, the
  one of `insert "/f" "text"` keeps the file and the text apart, and a flag of
  `search` that decides what matches, such as `-i`, is no longer dropped.
- With `language: pl` an error keeps the path it speaks of and mixes no English
  sentence into the Polish one; the answer to a sentence follows `language: pl`.

## [0.1.15] - 2026-12-28

### Added

- `nurt bash` loads the builtins of a shared object with `enable -f` and
  removes them with `enable -d` on Linux and macOS, when the executable is
  linked dynamically; the objects are those built for bash 5.3.
- `nurt pwsh` uses the .NET of the system for what it does not emulate:
  `Add-Type` with C# source code, `-Path`, `-AssemblyName` and
  `-OutputAssembly`, Windows Forms, WPF and every registered COM class.
- The installers and the packages check for .NET and download the .NET SDK
  together with Nurt when the computer has none.
- Remoting of `nurt pwsh`: NTLM and CredSSP over plain HTTP (port 5985) with
  encrypted messages, sessions that keep their variables and functions,
  sessions on this computer, `Get-PSSession`, the options `-ServerMode` and
  `-SSHServerMode`, and results as deserialized objects.
- `nurt node` has the modules `node:sqlite`, `node:repl`, `node:trace_events`
  and `node:inspector` with the server of `--inspect`: breakpoints, stepping,
  evaluation in a frame, the CPU and heap profiles, the heap snapshot and the
  code coverage of `NODE_V8_COVERAGE`.
- `nurt node` has its own HTTP/1 parser with the errors and the lenient flags
  of Node.js, HTTP/2 on both sides, WebAssembly in the contexts of `vm`,
  `ShadowRealm`, the module compile cache, and TLS with session resumption,
  tickets, revocation lists, PKCS#12 and the certificate errors of OpenSSL.
- `tls` and `https` of `nurt node` run on OpenSSL 3.5.9, a component in the
  folder `openssl` of the program archives that the installers and the packages
  place next to Nurt. It adds TLS 1.0 and 1.1, renegotiation, pre-shared keys
  and every cipher suite of Node.js. The folder is a required part of the
  installation: an installer stops when an archive does not hold it. The static
  musl archives and Windows on ARM use rustls, as does `NURT_OPENSSL=0`, and no
  other part of Nurt uses OpenSSL.
- `nurt node` has the global `Temporal` with every calendar of Node.js, and
  `Intl` writes dates, numbers, names and ranges in all locales and calendars of
  Node.js as its ICU does.
- `nurt node` has the module `node:ffi` with the option `--experimental-ffi`.
- `node:crypto` has ML-DSA, SLH-DSA, ML-KEM, Argon2, SPKAC, the curves P-224
  and secp256k1, encrypted keys and the certificate methods of Node.js.
- The interpreter of CMD reads `AutoRun`, `EnableExtensions` and
  `DelayedExpansion` from the registry, as `cmd.exe` does. It has a current
  directory for each drive, `pushd` with a share path, the regional format of
  the user for dates, times and numbers, the devices `nul` and `con` in `copy`
  and `type`, `/U`, the switches `/D`, `/T`, `/X` and `/-C` of `dir`, and a
  description of every internal command with `/?`.

### Changed

- The program has a new license, the Danaco Nurt License 1.0: it is free of
  charge for private and commercial use, also as an unmodified part of other
  products and services, and its source code is closed. The language libraries,
  the integrations, the editor support and the examples stay under the Apache
  License 2.0, and the documentation and the specification are under CC BY 4.0.
  The releases up to 0.1.14 stay under the Apache License 2.0.
- The public repository holds the releases, the documentation, the
  specification, the libraries, the integrations and the visual identity.
- The wizard of the Windows installer carries the current of the home page: its
  lines write the name in the splash, strip it off and write it again, lead
  through the steps of the rail and fill the progress. While Nurt is removed,
  the current runs back and the progress empties. On a display whose free part
  is smaller than the window, the window shrinks until it fits.
- The site gives the guides titles in both languages, shows the PowerShell
  specification in Polish, leaves out the blocks that only the tests of the
  examples use, and counts the commands of a group and the modules from the
  catalog and the table of dependencies. Charts and diagrams take the width of
  the text, and the section of legal information lists the rules and contacts.
- The opening of the home page fills the first screen: the lines of a current
  run past a larger three-dimensional mark and draw the title, and the current
  strips the title off again when it runs back. The same current leads through
  the whole home page: past the introduction, through a new section that
  compares the three steps of a usual shell with the seven steps of Danaco
  Nurt, and past the figures and the lists to the installation. On a telephone
  and an upright tablet the current runs over the whole width of the window,
  writes the title in four large lines and runs on behind two short buttons.
- The pages about the trash, the migration, the sandbox and agent platforms show
  slogans that change every four seconds; a thin bar shows when the next one
  comes, and a press on it stops the change. The title of these pages in search
  engines is a slogan of its own that stays the same.
- The Polish pages about the product, AI, the quality, the architecture, the
  design and the project open with texts that say what the reader gains.
- The guides, the documentation in English and Polish, the website and the
  diagram of the installation describe the extended interpreters: the debugger,
  the profiles and SQLite of `nurt node`, the .NET SDK of the installers and the
  container images, and the scripts of PowerShell that need .NET.
- The three-dimensional mark of the home page turns up to 60 degrees towards the
  pointer anywhere in the window and answers at once.
- The website gives search engines the date on which the content of a page
  changed, in the metadata and in the sitemap: the version line that a release
  writes to every file no longer counts, a Polish page has the date of its
  translation, and the landing pages have a date too. The build stops when a
  page has no date. The navigation of the documentation lists the pages of the
  open section and links to the other sections instead of all pages.
- The training packages of the website are built from the commit of the site by
  every build, after every change of `main` and for every release, and are no
  longer committed; the pages read their figures and example records, and the
  names of the archives their version, from the packages. A build without
  current packages stops with an error. The website also offers the task
  benchmark `nurt-bench`, the documentation with the specification, the texts of
  the website, its diagrams and charts, and the examples with the integrations
  as packages, and every release on GitHub carries all of them with the
  training packages and the identity files.
- The website shows the test results of the newest release check on Linux,
  Windows and macOS: the check posts them as commit statuses, and every build of
  the website reads them. The terminal session of the home page is recorded by
  the build with the program of the same commit.
- After a release IndexNow gets only the addresses that changed since the previous
  release. A retired address of the website redirects to the page that takes its
  place, and the build stops when a published address is missing without a
  redirect. The Polish catalog of commands declines the word after a count.
- The version step of a release also sets the version, the date and the revision
  of the website, which were changed by hand.
- The website and the change of version of a release are built on a virtual
  machine of the project, and the check of macOS runs in the public repository
  on request. The logs of its runs name the steps and their results.
- The install button of the website downloads the file of the release for the
  system of the visitor at once; on a phone and without JavaScript it opens the
  installation guide.
- The release command keeps the results of the release check and the built
  archives: a new head of the release branch whose tested inputs did not
  change uses the results of the checked commit again, and a repeated
  publication takes the finished archives. The date of the changelog, open
  pull requests and a missing winget token give a warning and no longer stop
  the release, and the checks on the machines have no time limit. Unfinished
  updates of the release, a failed build and a wrong signature or sum still
  stop it.
- A release check that is not green is a finding: the release command lists
  the failed steps and ends before the tag, and the status
  `nurt/release-check` is never `success` for it. The publication with such a
  check needs the option `--accept-findings "<reason>"`, which does not cover
  the readiness of the versions, the changelog and the website, the rule that
  the release branch contains `main`, the signatures and the sums, the
  licenses of the dependencies and the detection of secrets, private
  addresses and paths.
- The release command makes the archives and the draft of the release first
  and pushes the signed tag just before the publication. The tag of a release
  that does not exist or is a draft may move to the new head; the command
  refuses to move the tag of a published release.
- Unused dependencies, packages in more than one version, a public item
  without a description, the coverage below 80% and 90%, the Polish letters
  and the rules of style are warnings (`WARN`) of the checks and change no
  result. A missing producer header is added by the hook `pre-commit`.
- The limits of the code are 1400 lines of a file, 1000 lines of a function
  and a complexity of 100.
- A pull request is merged by the squash method; its title follows
  Conventional Commits with an area, the length of the title is not limited,
  and the trailer `Signed-off-by` is required and is not compared with the
  author. No review or approval of a pull request is required. A branch needs
  no open pull request; the workflow `Branch policy` checks the base and the
  title of a pull request and that one release branch is open. A hotfix has no
  limit of scope. The workflow `Main into release` merges `main` into the open
  release branch through the API of GitHub without a pull request. The rules
  of work are in one page, `docs/conventions/branches-and-releases.md`.
- The pull request template has four items.
- A push to `main` gets a reminder from the hook `pre-push` and is not
  blocked.
- `tools/website/search-console-report.py` submits the sitemap to Google only
  after a release or a rebuild of the website, not with every daily report.

### Fixed

- Differences of `nurt bash` from bash 5.3 in brace expansion, `history`,
  `type`, `test -t`, `mapfile -d ''`, unset array elements under `set -u`, the
  exported `SHELLOPTS` and `BASHOPTS`, aliases after a continued line and
  extended patterns.
- `nurt node` stops watching a signal at the moment its last listener is
  removed, so a script that then signals itself ends instead of waiting. A
  closed server frees its port at once, and the exit of a child process follows
  the end of its pipes and of its channel. `resetAndDestroy()` resets the
  connection, and TLS inside a TLS connection waits for the data written
  before it. `respondWithFile()` and `respondWithFD()` of HTTP/2 end the
  stream, and a session ends with a protocol error after a PING answer or a
  GOAWAY that is not valid. Processes that call `appendFile` on one file at
  the same time no longer overwrite the lines of each other.
- An error of a statement in `nurt pwsh` ends the statement, one of a cmdlet
  with `ThrowTerminatingError` ends the function, and a block of
  `ForEach-Object` or `Where-Object` goes on after it, as in PowerShell.
- `git.init` on Windows records `core.symlinks = false`, as `git` for Windows and
  `git.clone` do, also for an account that may create symbolic links.
- `$PSVersionTable.PSVersion` is a `SemanticVersion` and the other versions of
  the table are of the type `Version`; both are compared with each other and
  with a text.
- Differences of `nurt cmd` from `cmd.exe` of Windows 11 in the display of
  commands, the exit code and `ERRORLEVEL`, `set /a`, `setlocal`, `goto` and
  `call` outside a batch file, command extensions that are off, `dir`, `copy`,
  `move`, `del`, `rd`, `date`, `time`, `vol`, `color` and the code page of the
  output. `shift` moves `%0`, `%0` is the name as typed, and a side of a pipe
  that is not a program is read a second time as a command line. A program with
  `2>&1` writes its errors to the standard output of the interpreter.
- A worker thread of `nurt node` no longer ends the process with an assertion
  of the engine.
- A server of `nurt node` closes its port at once: a connection made up to 10 ms
  after `server.close()` was accepted and then reset.
- HTTP/2 of `nurt node` drops header fields with line breaks and other invalid
  characters, so that a value cannot add a field to the message.
- `network.route_add` on Windows finds the interface that reaches the gateway
  when the call names none, and reads the routing table after the change: a
  route that `netsh` did not add or remove is an error. The removal of a route
  with a metric no longer reports a success without an effect.
- `undo` that runs several programs reports the changes of all of them, so the
  undo of the removal of an account shows that the account is created again,
  and `redo` and the next `undo` take all of them back. The files that return with them, such as
  the home directory of the account, are in the report too. An `undo` that waits for an approval no
  longer marks its operation as undone.
- `nurt bash` keeps the bytes that are not UTF-8 in texts, variables, file
  names and pipes.
- `wait %N` and `wait PID` of `nurt bash` keep the other finished jobs, and
  `wait PID` returns the status of a process again, instead of 127. `jobs`
  numbers, marks and describes the jobs as bash does.
- `install.sh` names the interpreter links that it creates and the programs of
  the system that they take the place of, and its usage describes
  `--no-interpreter-links`.
- `nurt service install` on Windows registers the task for the account of the
  process also in a session over SSH, where the environment names the workgroup.
- `package.search` and `package.list` read the index of winget from the package
  of its source, in the schema 2, and find a package by its moniker and tags.
- A file with the read-only attribute of Windows can be removed, as on the
  other systems; a refusal to change its content names the program that clears
  the attribute.
- `run` on Windows starts a program in a directory written with the prefix
  `\\?\` by its drive path: `cmd` left such a directory for the one of Windows
  and ran its commands there.
- An `undo` whose source entry cannot be read for a moment, for example because
  another program holds its file open, no longer leaves that entry available in
  the history: the state is written by the next pass of the recovery.
- `disks.partition` on Windows gives `diskpart` a script file: a disk or a
  partition that does not exist is an error with the text of `diskpart` and no
  longer a success.
- A failed `network.dns_set`, `network.route_add`, `disks.partition`,
  `vm.create` or directory command that is known to have changed nothing is no
  longer reported as irreversible. A failure whose effect is not known, as
  after a time limit, keeps the mark.
- `directory.create` creates users, groups and computers with the standard
  classes on a server that is not Active Directory, such as OpenLDAP, and the
  other commands of the group find them. `directory.member` reads the members
  of a group there, so it removes a member and is undone.
- The options of `nurt run <file>` are accepted before `run`, before the file
  and after it, `--privilege` and `--as-user` included.
- `nurt migrate --base DIR` joins the relative paths of the script to the
  directory; the messages name the option instead of a parameter that the
  command does not take.
- `nurt catalog check-distance`, which no build had, is not in the help.

### Removed

- The check of the known vulnerabilities of the dependencies from the release
  check (the step `advisories`); the alerts of GitHub report them.
- The limit of the size of the archives and of the dependency trees
  (`tools/release/size_budget.py`, `size-budget.json` and the step
  `size-budget`).
- The rule against mentions of tools of authorship (`tool-mention` and
  `tool-mark`), the hook `commit-msg` with the trailer `Item`, the workflow
  `Hotfix` with `tools/ci/check-text-only.py` and the review requirement of
  `.github/CODEOWNERS`.
- The documents that listed the gaps and the limits of the product:
  `tests/shcompat/REPORT.md`, `docs/architecture/library-modules.md`, the
  list of the gaps of the activity of agents and the table of the steps that
  the bindings skip.
- The program `tools/website/request-indexing.py`, which asked the Indexing API
  of Google to crawl up to 200 addresses a day: the API serves only pages of
  job postings and live streams, and no address asked for was indexed. The daily
  report of the index coverage stays.

### Security

- The build of the website uses `domutils` 4.1 through `css-select` 7, without
  the six reported weaknesses in the handling of deeply nested documents and
  feeds. The program and the published site do not contain the library.

## [0.1.14] - 2026-12-23

### Added

- The built-in Node runtime has the object `Intl`: number, date, list,
  relative time, duration and plural formats, collation, segmentation,
  display names and locales, with the data of 941 locales taken from the ICU
  of Node. `toLocaleString`, `toLocaleDateString`, `toLocaleTimeString`,
  `localeCompare`, `toLocaleUpperCase` and `toLocaleLowerCase` follow the
  locale. An option without data throws a `RangeError`.
- `sandbox.store = "disk"` keeps the writes of a layer on the disk while
  its program runs: in `<sandbox.store_dir>/sb<N>`, or in the directory
  `disk` of the layer when `sandbox.store_dir` is empty, removed when the
  export ends. The overlays keep the store out of their lower layers through
  a skeleton, the mode `rootless` then does not need the extended attributes
  of `tmpfs`, and a store that no overlay can keep out ends with
  `E_UNSUPPORTED` and the reason `store_dir`.
- A host whose kernel does not mount the overlay file system in a user
  namespace builds layers in the mode `rootless_fuse` with
  `fuse-overlayfs` (`sandbox.mode = "fuse"`, or `auto`); the export reads
  the whiteout files and opaque marks of `fuse-overlayfs`.
- The plan of the mounts of a layer reads the mount table with the system
  calls `listmount` and `statmount` when the kernel gives every field, and
  from `/proc/self/mountinfo` otherwise.
- The administrator builds copy-on-write layers in the mode `identity`:
  every identifier of the host is mapped on itself (`0 0 4294967295`), so
  the program sees the real accounts of the files, writes in `/usr` or
  `/etc` and gives files other accounts or the bits setuid and setgid
  inside the layer. The directories of the view take the account, the group
  and the mode of the host, the export records `uid` and `gid` of every
  entry, and a commit by the administrator gives them back.
  `sandbox_identity: user` runs the program as the account that owns the
  state directory, `root` as the administrator. A layer of an elevated call
  has `elevated: true` and its backend in its record, and every later
  `sandbox.show`, `sandbox.changes`, `sandbox.commit`, `sandbox.discard` and
  `run … sandbox: "sb<N>"` on it goes to that backend with
  `elevation_reason: elevated_layer`.
- `run … sandbox: "sb<N>"` continues a waiting layer (`pending`,
  `partial`) of the session: the earlier changes are written again into the
  view before the program starts (without the entries that a commit already
  moved), the new export keeps the newer state of every entry, and a run
  that fails, also when its supervisor is killed, gives the layer its
  earlier changes and state back with the note `continue_failed`. A missing layer, one of another session or one
  that waits for nothing is `E_NOT_FOUND` with `problem = sandbox`, a
  running layer or one whose commit waits for its log entry `E_IN_USE`.
- A copy-on-write layer filters and records the system calls of its
  program. The program installs a seccomp filter (for `x86_64` and
  `aarch64`) after `PR_SET_NO_NEW_PRIVS`: another architecture and `x32`
  kill the process, the profile `sandbox.hardening` denies the loading of
  kernels and modules, `bpf`, `perf_event_open`, `userfaultfd`, the key
  rings, `io_uring`, the mounts, `setns` and `unshare` with `EPERM`
  (`strict` also `ptrace` and `process_vm_*`, `relaxed` keeps the mounts
  and name spaces), and `clone3` gives `ENOSYS`. With `sandbox.observe`
  the supervisor answers the notifications of `execve`, `execveat`,
  `connect` and `sendto`: the starts of programs go to `processes.jsonl`
  with their parent, depth and arguments without secrets (`--password`,
  `--token`, `NAME=value` of a secret, passwords of URLs become `***`), the
  attempts to connect go to `network.jsonl` grouped by address, port,
  protocol and verdict (`blocked`, `allowed`, `observed`); a socket path
  gets `EACCES` with the network `block`. `sandbox.show` takes `part:
  processes` and `part: network` and returns the new records
  `sandbox_process` and `sandbox_net`; the layer counts `processes` and
  `net_attempts`. `sandbox_net: log` runs the program in the network of
  the host with every attempt recorded; `log` and `allow` mark the run
  irreversible with the reason `network` and add the note `net:log` or
  `net:allow` to `partial_isolation`. The new note `network_attempt` names
  the attempts to addresses outside the loopback interface; more events
  than `sandbox.max_events` give the note `events_limit` and the notable
  `sandbox_limit`. A kernel without seccomp notifications refuses a layer
  that records calls with the reason `seccomp_missing`.
  `sandbox.enabled` is `true` by default.
- `remote.run` uploads a temporary engine to a Windows host over ssh. A
  host whose login shell (`cmd.exe` or PowerShell of OpenSSH for Windows)
  does not find `sh` is probed with PowerShell through `-EncodedCommand`:
  `AMD64` gives `x86_64-pc-windows-msvc`, `ARM64` gives
  `aarch64-pc-windows-msvc`. The scripts of the phases travel in the
  standard input after a short start script, so the command line stays
  below the limit of `cmd.exe`. The engine is unpacked to `nurt.exe` in
  `%TEMP%\nurt-rpc.<guid>` (or `%ProgramData%` when the path of `%TEMP%` has
  a space), a new access list leaves the account as the only one with
  access, the engine runs by its path with the state directory `%LOCALAPPDATA%\Nurt`,
  and a separate connection removes the directory after every run; the
  marker `remote:<host>#engine` says whether the directory is gone.
  `engine_cache: user` keeps the engine in
  `%LOCALAPPDATA%\nurt-remote\<version>-<target>`. A host that refuses to
  start the engine ends with `E_PERMISSION` and `problem =
  execution_blocked`. `engine_file` and `remote.engine_dir` take release
  archives `.zip`, whose entries outside the archive and links are refused,
  and the running `nurt` serves a Windows host of its own target. In the
  mode `auto` a phase A that fails without an answer of an engine is
  followed by one probe of PowerShell, which on a host other than Windows
  leaves the result unchanged.
- `sandbox.commit` moves the pending changes of a copy-on-write layer into the
  system through one transaction of the trash: one log entry of the kind
  `sandbox.commit` that one `undo` reverses. `paths` and `exclude` choose the
  entries (a path names its tree, a text with `*`, `?` or `[` is a glob), a
  directory the layer created above a chosen entry comes with the flag
  `implied`, and special files and files with setuid or setgid stay pending
  unless `allow_special` lets the latter in. Every entry is compared with the
  system first; `conflict:exists`, `missing`, `type_changed`,
  `changed_in_system` and `symlink_in_path` end the call with `E_STALE` and
  their fixes, are left pending with `on_conflict: skip` and the new note
  `sandbox_conflict`, or are applied with `on_conflict: overwrite` except a
  missing path and a link in the path. The layer records the commit in
  `commit.json` and agrees it with the log at every later read, so it becomes
  `partial` or `committed` with `committed_op`; a later commit takes the rest,
  and the entries of an undone commit wait again. A created directory has the
  mode of its entry whatever the umask of the process.
  The ready lines of a layer name `sandbox.commit` and quote the layer of a
  changing command (`sandbox.commit "sb1"`, `sandbox.discard "sb1"`), which
  runs without a confirmation of the correction.
- `undo` with `on_conflict: merge` or `force` takes `on_overlap: keep_later`:
  the hunks of the operation that a later change touches stay as they are
  now, the other hunks are undone, and the merged file lists the hunks left in
  `skipped` (`skipped_hunks` in the summary); the default `refuse` fails with
  `E_LOG_CONFLICT` as before, and the error of an overlap offers
  `on_overlap: keep_later` first. `follow_rename: true` merges the undo into
  a file that later logged operations moved or renamed, at its new path
  (followed by content hash, up to 16 renames; `followed` names both paths).
  `redo` takes `on_conflict: merge`, which applies the changes again inside
  text changed after the undo; a conflict of `redo` that the merge resolves
  offers `redo N on_conflict: merge` first. Both options fail with
  `E_INVALID_VALUE` without a merge.
- `run` with `sandbox: true` runs the program in a copy-on-write layer
  `sb<N>` on Linux, with `sandbox.enabled = true`: the hidden subcommand
  `nurt sandbox-init` builds new user, mount, process, network, IPC and host
  name spaces, an overlay file system over every mount of the host with its
  writes in a memory file system of `sandbox_limit` bytes (default
  `sandbox.max_size`), a fresh `/proc` and `/dev`, and hides the state
  directory of Nurt and the paths of `sandbox.mask`. The real files do not
  change and the run keeps no trash entry; the changes of the layer are
  exported to `entries.jsonl` and `files/` of `<state>/sandbox/sb<N>/`, and
  the `exec` record names the layer in its new field `sandbox`. The
  parameters `sandbox_net` (`block`, `log` or `allow`), `sandbox_exit` (`keep` or
  `discard`), `sandbox_limit` and `sandbox_identity` (`user` or `root`)
  shape the layer; a signal of stopping reaches the program, and the writes
  made until its end are exported.
- The changes of a copy-on-write layer reach the report: the report of
  `run … sandbox: true` has the new field `sandbox` with the record of the
  layer and its first 20 changes as `change` records with `store: layer`,
  which never enter `changes`, `@changed` or the log, and the text shows the
  layer, its changes and the next steps. The new command `sandbox.changes`
  lists all the changes of a layer with `path`, `glob`, `diff` (hunks of text
  files up to `sandbox.diff_max_bytes`; `diff_omitted_secret` for files of
  `sandbox.diff_exclude`, `too_large_to_compare`, `binary`) and `conflicts`
  (`conflict:exists`, `conflict:missing`, `conflict:type_changed` against
  the system as it is now); the flags `whiteout`, `symlink`,
  `special`, `not_committable`, `setuid`, `setgid` and `mode_only` describe
  the entries. New notes: `sandbox_pending`, `sandbox_limit`,
  `partial_isolation` and `special_permission`.
- `remote.run` keeps the temporary engine on the host with the new
  parameter `engine_cache: user` (key `remote.engine_cache`, default `none`):
  the engine stays in `$HOME/.cache/nurt-remote/<version>-<target>`
  (macOS: `$HOME/Library/Caches/nurt-remote`) with mode 0700, its SHA-256 is
  compared before every use, and a valid entry is copied into a new private
  directory, so the next calls upload nothing; an entry that differs is
  replaced, a cache that is a symbolic link or has another mode is neither
  used nor written, and the cache keeps the two entries used last and removes
  the entries not used for 30 days. The marker `remote:<host>#engine` names
  the use of the cache. The new parameter `remote_session` opens a named
  session in `initialize`, so that `undo` and `history` on the host keep to
  its operations.
- `remote.run` reaches a host without `nurt` over ssh: with the new
  parameter `engine` (key `remote.engine`, default `auto`) a host that has no
  `nurt` gets a temporary engine, which is uploaded compressed over the
  standard input of `ssh` into a private directory `nurt-rpc.*` with mode
  0700, checked by its SHA-256, run and removed, also after an error or a
  cancellation. A host with `nurt` is served by it in one connection as
  before. The engine is the file of `engine_file` (a program or a release
  archive `.tar.gz`), the running `nurt` when it is a static build of the
  target of the host, or the release archive of the directory
  `remote.engine_dir`, checked against its `checksums.txt`; Linux on `x86_64`
  and `aarch64` and macOS are served. Its log and trash lie in the durable
  state directory of the account on the host, so that `undo` there reverses
  its changes, and the report has the marker `remote:<host>#engine` with the
  target, the version, the SHA-256 and the ready call that undoes the
  operation on the host. `approve_remote` approves the critical commands of
  the program on the host, and `transfer_wait` bounds the probe and the
  upload. The new section `[remote]` of the configuration holds
  `remote.engine`, `remote.engine_dir`, `remote.engine_max_bytes` and
  `remote.stale_after`, with the variables `NURT_REMOTE_ENGINE` and
  `NURT_REMOTE_ENGINE_DIR`. `ssh` now runs with `ClearAllForwardings=yes`.
- `sandbox.check` (group `sandbox`, Linux) reports whether the host can run
  programs in a copy-on-write layer: the mode a layer would use (`rootless`,
  `identity` or `fuse`), the state of user namespaces, of the overlay file
  system in a user namespace, of the `user.*` attributes of `tmpfs`, of
  seccomp notifications and of `fuse-overlayfs`, and every reason that stops
  a layer with its fix, such as `apparmor_userns_restricted` with the switch
  `kernel.apparmor_restrict_unprivileged_userns=0` on Ubuntu 24.04. The new
  section `[sandbox]` of the configuration holds the keys of the layers.
  The new error code `E_SANDBOX_CORRUPT` names a damaged store of a layer,
  and `E_UNSUPPORTED`, `E_NOT_FOUND` and `E_IN_USE` may now occur in the stage
  `plan`. The specification `spec/sandbox.md` records the facts of Linux
  that the layers rely on, measured on kernel 7.0.
- `sandbox.list`, `sandbox.show` and `sandbox.discard` (group `sandbox`,
  Linux) manage the store of the layers in `<state>/sandbox/` of the account:
  the list returns one record of the new kind `sandbox` per layer of the
  session (`state`, `all_sessions`, `limit`) and removes first the layers
  that `sandbox.retention`, `sandbox.pending_max_age`, `sandbox.max_layers`
  and `sandbox.store_max_size` no longer keep; `show` returns the record of
  a layer or the steps of its plan of mounts (`part: mounts`); `discard`
  removes one layer, also a damaged one, or every layer older than
  `older_than`, refuses a layer whose program runs with `E_IN_USE` and marks
  the loss of its content as irreversible (`purged`). A layer whose process
  ended while it ran is reported as `lost`. The plan of the mounts gives every
  mount of the host an overlay, a view of another overlay, a fresh kernel file
  system, a read-only or writable bind by `sandbox.unsupported_fs`, or hides
  it; it is a pure function of the mount table, tested on recorded tables.
- `undo on_conflict: merge` undoes an older operation inside a text file
  that changed afterwards and keeps every later change, by a three-way merge
  of the content before the operation, after it and now; unlike `force` it
  overwrites nothing: a later change of the same lines, binary content, a
  removed or replaced entry, a later change of attributes or a later rename
  fails with `E_LOG_CONFLICT` (`overlaps` with the reasons `overlap`,
  `not_content_change` or `later_entry_beyond_content`) and changes nothing.
  The outcome of `merge` and `force` lists every merged file in `merged` with
  the hunks undone and kept and the lines of each, the summary counts
  `merged_files`, `undone_hunks` and `kept_hunks`, and the preview lists the
  same in `merges`. When `report` fails with a conflict that the merge
  resolves, the first program in `fix` uses `on_conflict: merge`.
- The page Danaco Nurt in numbers (`/product/at-a-glance/`, English and
  Polish) gathers the size of the code, the commands by area, the replaced
  shells and tools, the languages and formats, the checks and a comparison
  with other shells; the counts of the commands, the crates and the grammars
  come from the repository at the build, the lines of code from tokei on the
  tree of the tag, and the tests from the release check. The website of 0.1.13
  carries it since 19 December 2026.
- Every release archive carries `THIRD-PARTY-NOTICES`: the third-party
  crates compiled into the program (or the library) of the target, with
  version, license expression, repository and the license texts, each text
  written once. `tools/release/third_party_notices.py` writes it from
  `cargo metadata`; a crate without a license file gets the standard text of
  its license from `packaging/release/license-texts/`. The archives also
  carry `SECURITY.md`.
- The Windows setup and `install.ps1` put `README.md`, `CHANGELOG.md`,
  `SECURITY.md`, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES` and the images of
  the README into the root of the installation, with or without the
  documentation; until now `README.md` and `CHANGELOG.md` came only with the
  optional documentation, inside `doc\`. A folder not named `bin` that the
  program shares with other programs gets `nurt.exe` and the three license
  texts only (`install.ps1` gave it no license text at all).
- The Windows setup keeps the previous version: an update to another version
  moves the earlier installation to `<root>\backup` (setup log entry
  `keep_previous`), and Restore in the wizard or `--restore-previous` swaps
  the two versions, so that a second Restore returns to the newer one. The
  entry in "Installed apps" names the version that came back. One previous
  version is kept; Undo removes it with the program. A root that holds files
  of other programs keeps no previous version.
- A hotfix lane into `main`: a pull request from a branch `hotfix/<topic>`
  into `main` that changes only comments, file headers and the prose of
  Markdown files is merged without a release. The workflow `Hotfix`
  (`text-only-fix.yml`, event `pull_request_target`) checks the change alone
  with `tools/ci/check-text-only.py` in milliseconds (code without comments,
  strings, heredocs, YAML block scalars, directives and Rust doc comments
  stay equal; Markdown headings, code blocks, components, images and link
  targets stay) and posts the status `nurt/release-check` of the head. The
  workflow `Main into release` merges `main` into the open release branch
  after a hotfix, Branch policy and `tools/ci/check-branches.sh` accept the
  hotfix branches, and the preflight of `release.sh` refuses a release branch
  that does not contain `main`.
- `tools/website/search-console-report.py --coverage` inspects every address
  of the sitemap with the URL Inspection API (no more than 1900 a day, four
  threads) and adds to the report the index coverage by state and by section
  (language and first part of the path), the addresses with a problem (a
  state other than indexed or waiting for a crawl, a robots or fetch failure,
  a canonical that Google chose against the page) and the file
  `coverage-<date>.tsv`. The Core Web Vitals of PageSpeed Insights come
  through the service account of `--key` (OAuth, scope `openid`) instead of
  an anonymous call, which Google refused with HTTP 429; `--pagespeed-key
  FILE` gives an API key instead.
- `tools/website/request-indexing.py` asks Google through the Indexing API
  (URL_UPDATED) to crawl the not indexed addresses of the coverage file: the
  unknown ones first, then the discovered and the crawled ones, the shallow
  paths before the deep ones, no more than 200 a day of the quota (midnight
  in America/Los_Angeles; the requests already sent that day count), an
  address again after 14 days at the earliest; `indexing-requests.tsv`
  records every request. `--coverage` also takes the directory of the
  reports and reads its newest `coverage-*.tsv`.
- The design pages of the site show the identity as plates instead of tables:
  the construction of the mark on its grid, the drawings for small sizes on
  their pixel grids, the clear space, the palette with the contrast of each
  colour, the wordmark with its pair corrections, the layouts, the minimum
  sizes, the ten variants on the seven grounds, the variant for each ground
  and the forbidden uses. The chart generator draws them at every build from
  `branding/identity.json`, `branding/identity.md`, the print geometry and the
  production SVG files, each plate with the table of its data.
- The pages of the site show structured content as native HTML components
  of `website/src/components/content/` instead of tables and lists: `Matrix`
  (the comparison with other shells on Danaco Nurt in numbers), `Steps` with
  numbers, code names and tones (the steps of the engine and of the language,
  the handling of security reports), `Transitions` (the recovery after a crash
  and the states of a volume short of space on Reliability, the changes of the
  approved identity on Design), `Bars` (the accepted training pairs by source)
  and `Anatomy` (the parts of a commit message on Engineering standards). The
  plates `brand-tokens` and `brand-site-contrast` draw the colour tokens and
  the contrast pairs of the site from `branding/` and the style tokens.
- `undo` with `on_conflict: force` or `merge` merges text files of up to
  8 MiB that changed after the operation: the content after the change of a
  text file larger than 64 KiB is kept in the file `after.<index>.zst` of the
  entry directory (Zstandard level 3, at most 32 MiB per operation, member
  `after.content_file` of the manifest), whose bytes count in the bytes held
  by the entry. The merge reads it only when its SHA-256 equals the hash
  recorded after the operation. Until now such a file was refused with
  `content_not_kept`. When the entry keeps no such content, the merge takes
  it from the newer entries of the same file (at most 256), again only with
  the recorded hash.
- The merge of `undo` handles every encoding of `nurt-text` (UTF-8, UTF-16,
  windows-1250, iso-8859-2, windows-1252, ibm852) and writes the result in
  the encoding and with the byte order mark of the file; contents of
  different encodings are refused with `encoding_mismatch`, and an operation
  that changed only the line endings with `eol_conflict`. The entry keeps the
  content after the change in each of these encodings, not only in UTF-8.
- `undo` with `on_conflict: force` or `merge` undoes several operations of
  the selection that changed one file by merging their undo as a chain from
  the newest, instead of refusing them with `several_operations`; the reason
  remains for a file that changed between two of them.
- `remote.run` with `engine_download: true` (key `remote.engine_download`,
  variable `NURT_REMOTE_ENGINE_DOWNLOAD`) downloads the release archive of
  the running version for the target of the host, `checksums.txt` and
  `checksums.txt.asc` with `curl` from `NURT_RELEASES_URL` (by default the
  releases on GitHub), checks the signature with `gpg` and the release key in
  a temporary home of its own, then the SHA-256 of the archive, and keeps the
  files in `remote-engines/<version>/<target>/` of the state directory. There
  is no mode without the check: a missing program ends with
  `E_EXTERNAL_MISSING` (`curl_missing`, `gpg_missing`), a signature that is
  not valid with `E_HASH_MISMATCH` (`signature_invalid`), a failed download
  with `E_NETWORK` (`download_failed`). A release directory of
  `remote.engine_dir` with `checksums.txt.asc` is checked the same way when
  `gpg` is installed, and the marker of the engine says `signature=verified`
  or `signature=unverified`.
- `remote.run` over WinRM uploads a temporary engine to a Windows host
  without `nurt` (`engine: auto` and `engine: upload`): the PowerShell phases
  of the Windows host over ssh run as commands of WinRM, their input goes
  through a pipe, the compressed engine in messages of 192 KiB, and the
  directory goes after every run. The variable `NURT_REMOTE_ENGINE_CACHE`
  sets the key `remote.engine_cache`.
- The guide `docs/guides/sandbox.md` shows the copy-on-write layers from
  the check of the host to the commit, the conflicts, the network, the
  layers of the administrator and the hosts that refuse a layer; the page
  `docs/architecture/sandbox.md` describes the processes, the plan of the
  mounts, the store, the export, the filter of the system calls and the
  commit. The website has the page Sandbox (`/product/sandbox/`), and the
  security policy, the guide of several agents, the policy of integrators
  and the pages of security, effect reports and undo describe the layers.

### Changed

- The release check runs Linux and Windows on virtual machines of the project
  (`tools/release/machine-check.sh`) and only macOS on GitHub
  (`release-check.yml`), both at the same time. The macOS archives are built in
  the same run and the Linux and Windows archives beside it, so the publication
  after the check only signs and uploads. A system that passed for a commit is
  not checked again. The workflows `ci.yml`, `release.yml` and
  `bindings-go.yml` are gone, and the workflows of the other bindings only
  publish.
- The release check is meant to end within 30 minutes: its steps run in lanes at
  the same time, the tests of the workspace run once on Linux, in the build that
  measures the coverage, and macOS runs the tests in four parts and builds the
  program and the library of each target in jobs of their own. The tests with
  100 000 files use 5 000, the test of a large output writes 128 MiB in place of
  1 GiB, and the copy of a file above 2 GiB is compared at its written regions.
  The content check chooses the entries of its allow list once per check in place
  of once per file, and the programs `cargo-deny` and `cargo-machete` are
  downloaded with a fixed SHA-256 in place of compiled.
- The programs that the tests of the bindings call are built without the
  optimisation of the published program; that build took up to 25 minutes in
  one job.
- The formats `compact` and `markdown` write one sentence, `paths resolved
  against base <directory>`, in place of one correction for each relative path
  of a call with `base`, and a record `job` with its state and output only; the
  line `hidden fields` counts the rest. Verbosity `verbose` shows everything as
  before, and the format `json` is unchanged. `jobs "jN"` in the format
  `markdown` no longer leaves the output of the job out.
- `remote.run` with `engine: upload` over WinRM no longer ends with
  `E_UNSUPPORTED` (`engine_via_winrm`), and `engine: auto` over WinRM no
  longer falls back to the installed engine only. The call that undoes the
  operation of a temporary engine names the transport of the call
  (`via: winrm` or `via: ssh`).
- `uninstall.exe` of the Windows setup is the wizard built without the
  program archive (7.1 MiB) instead of a copy of the whole setup (about
  67 MB), so that the installation folder no longer keeps a second copy of the
  archive. `build-release.sh` builds and signs it first and embeds it in the
  setup (`NURT_SETUP_UNINSTALLER`); its Maintenance offers Restore and Undo.
- The workflows pin the actions that ran on Node.js 20 to their current
  releases on Node.js 24: `actions/checkout` 7.0.1, `actions/cache` 6.1.0,
  `actions/upload-artifact` 7.0.2, `actions/download-artifact` 8.0.2,
  `actions/setup-node` 7.2.0, `actions/setup-python` 7.1.0, `actions/setup-go`
  7.1.0, `actions/setup-java` 6.3.0, `actions/setup-dotnet` 6.1.0,
  `docker/build-push-action` 7.4.0, `docker/login-action` 4.8.0,
  `docker/metadata-action` 6.2.0, `docker/setup-buildx-action` 4.4.1 and
  `docker/setup-qemu-action` 4.4.0, each by the commit of its tag, so that the
  runs no longer warn about the Node.js 20 runtime. A downloaded artifact
  whose digest differs from the uploaded one now fails the job.
- The documentation of `nurt test` calls its temporary directory the test
  directory instead of the sandbox, so that the word sandbox names only the
  copy-on-write layers and the WebAssembly sandbox of the extensions. The
  status page counts 237 commands: 38 core commands and 22 optional groups.

### Fixed

- `http.serve` lets a client read the whole answer before the connection
  closes. A request that was refused before it was read (`429`, `503`, `413`,
  `400`) could reset the connection, and the client then lost a part of the
  answer, for example `Retry-After`.
- A program on a remote host that runs longer than 3.5 s returns its result. The
  remote engine answered `running` and ended with the session, so the result was
  lost. A client of `nurt serve` asks for the complete answer of every call with
  `capabilities.background: false`.
- The changes of a `run` over input records are one entry of the log. Every batch
  had an entry of its own, and the `undo` that the result named brought back the
  files of one batch only.
- `exists` answers `false` for a path below a file, and `exists("/a")` works in the
  arguments of a command that are evaluated once.
- `attributes` with `recursive: true` also changes the content of a directory that
  only the call itself makes readable; before, the call had to be repeated.
- `patch` keeps the encoding and the mode of the file that a copy is made from.
- `undo` of a program that removed or changed a file with several names brings back
  every name. A system can report the change for some of the names only, and on
  macOS a removed name was then neither listed nor restored.
- `wait -n` of the shell compatibility returns the status of a job that ended
  before the call; it could end with 127 when the shell had collected the job
  between two commands. With jobs or process numbers it returns after the first
  of them ends, as bash does, and no longer waits for all of them.
- A command after another change in `steps` or `&&` (`git.checkpoint`,
  `git.commit`, `code.rename`, `recipe save`, `schedule.create`, `sql` and the
  commands of extensions) changes its own files. It could write a commit hash
  into the file of the step before it, or end with `E_STAGE_FAILED` or
  `E_STALE`.
- A preview of several steps plans each step on the files as the steps before
  it leave them: `write` and then `replace`, `copy` or `move` of the new file
  no longer end with `E_NOT_FOUND`. A step that needs the result of a program,
  a database or a repository says that its plan is known only after them.
- `redo` never writes the content that a failed `verify` refused.
- A path with `..` after a link is refused by every command with both entries
  that it may mean; the correction of the path removed the directory of the
  link.
- The first line of a chain that wrote files and ran a program names the
  operation to undo (`write … && run …`); it left the number out because the
  effect of the program cannot be taken back.
- An operation on many files that `SIGKILL` ended is in `history`, and `undo`
  brings the changed files back.
- Operations made without a session, for example on the command line, count
  together as one session that is still open: the limit of steps no longer
  expires them after a moment.
- `undo` of administrative commands takes the operations back one after
  another instead of undoing the last `undo`, and `redo` repeats them whole.
  `undo` of `accounts.remove` keeps the password, the identifiers and the
  groups of the account.
- `undo file:` takes a merged `undo` for a logged change, and `undo since:` with
  `file:` leaves out the entries that do not concern the file.
- `undo`, `redo`, `history`, `sandbox.list`, `trash.pin` and `session.changes`
  read a log of thousands of entries on several threads and find the volumes,
  the limits and the index once instead of once per entry.
- `write` and `create` return a record of their effect, so `count` and
  `assert paths: 1` after them see one target.
- The changes of an earlier step are no longer listed as observed while a
  later `run` ran. A loop whose last turn changed nothing no longer says
  `nothing matched`. `next` keeps the number of all matches, a count of the
  whole output leaves nothing for `next`, a filtered output names the number
  of the matching lines, and `mass_delete` gives the size of a directory.
- `edit` and `replace` with `whitespace: indent` or `normalize` find what
  `search` finds.
- Columns of `sql`, `split` and `parse` named `path` or `no` come before the
  place of the row in `select`, `filter` and `fields`.
- `code.rename` without a language server leaves the parameters and variables
  of functions alone that only share the name of the symbol; it renamed them in
  every file of the project. The rename of such a variable stays in its
  function, and the value of a named argument (`f(x=name)`) belongs to the
  variable.
- `code.rename`, `code.references`, `code.definition` and `code.edit` take a
  directory as `path`. A rename in a project larger than
  `code.index_max_files`, or in a directory left out of the search such as
  `build`, reads the files around the symbol first; it left out the files next
  to it.
- `git.blame` takes a relative path, `git.tag` signs as `tag.gpgSign` says and
  asks for a message, `git.commit` with only untracked files names them, and
  `git.review` finds passwords and tokens without quotes, each once.
- `set` quotes the values of `.env` so that a shell reads them unchanged.
- `session base: null` removes the base directory.
- Translated bash gives the results of the programs: `grep -c` counts lines
  and lists files with none, `tr a-z A-Z` changes only these letters (new
  functions `upper_ascii` and `lower_ascii`), `awk` skips white space at the
  start of a line, `du -sh` runs as the program, and a pipe with a command
  without a translation runs whole as a pipe of programs.
- The prompt and the banner of a session show the name `Nurt` with a capital
  letter; `nurt -V` is unchanged.
- `schedule.list`, `schedule.remove`, `schedule.pause` and `schedule.resume`
  take the label of one schedule, as `schedule.run` and `schedule.history` do.
- A result of `code.symbols` says which command fell back to the syntax
  analysis.
- `patch` refuses a hunk without context that would land in another line
  of the file instead of moving it to the end of the file.
- `set` lists every key that it created in JSON, YAML and TOML, and
  creates a YAML file that does not exist yet or holds only comments.
- `privilege` and `as_user` written on a stage inside a construct (`&&`,
  `steps`, `when`, `each`) or a `let` raise the rights of the call. They were
  ignored, and the program ran with the rights of the account.
- `undo` no longer ends with `E_PERMISSION` because of a file of a later entry
  that the account cannot read.
- `undo` and `redo` without a number never choose an operation made after the
  call, also for a job in the background, with raised rights and for an empty
  log, and an `undo` with nothing to undo answers at once.
- `undo` gives a removed directory its owner, extended attributes and access
  control list back and names what it cannot restore in `irreversible`.
- The marks of a session, the pins and the audit records carry the time of the
  clock.
- `history` shows an `erase` as expired, and `state: expired` lists the expired
  entries of the session.
- The files that other operations of the account write while a long `run` goes
  on no longer belong to the run, also when such an operation has not ended
  yet, so the `undo` of the run leaves them.
- A `run` whose automatic detection of changes was skipped warns in the usual
  result that its changes are not tracked and that `undo` cannot revert them.
- A program that waits for a processor on a busy host is not taken for a
  stalled one.
- `sandbox.commit` keeps the names of one file (hard links) one file; the
  entries of the layer have the field `link_to`. A layer is committed again
  after every `redo` of its commit, also a repeated one.
- The translation of bash keeps destructive commands in the journal: `find`
  with `-delete` or a removing `-exec` and `truncate -s 0` become `remove` and
  `write`, and a form without a translation ends with an error instead of
  running. `find X -delete` removes `X` too.
- In translated bash the command after `&&` runs only when the one before it
  succeeded, and the one after `||` only when it failed.
- In translated bash `DIR/*` names directories as well as files, without the
  hidden ones, and `cp -r DIR/. T` copies the contents of `DIR` into `T`.
- In translated bash `uniq` merges only adjacent lines, `cut` prints a line
  without the delimiter whole, and `sort FILE | uniq`, `tail -n +K` and
  `head -n -K` are translated.
- `Remove-Item` of a path that does not exist is an error, as for `rm`;
  `-ErrorAction SilentlyContinue` skips it.
- `write` and `create` with a path relative to `base` keep `privilege:
  elevated`. A program that raises the rights of only some of the pipelines
  that change things is refused before it runs.
- The `fix` of an unknown parameter keeps `limit`, and the one of an unknown
  field names a field with the same meaning. The error lists only the fields of
  the record, and `select` with another one is refused before the run.
- A `steps` that changed something no longer says `nothing matched`, a failed
  script is named by the command that failed, and the counts of lines include
  the deleted files.
- `undo` of a run and the rollback of `steps` bring back an entry whose kind the
  program changed: a symbolic link that it renamed or replaced by a file or a
  directory, a file replaced by a directory, and a directory replaced by a file
  or a link. The previous target of the link was not kept, a directory renamed
  with a link in it ended the undo with a conflict, and files of a directory
  replaced by a link were written through the link into another directory. A
  directory replaced by a link to one with the same names is restored as well.
- `run` whose changes cannot be recorded in the log says so in a warning. It
  answered `OK` without changes, and the next call could put the previous
  content of the files back.
- `git.commit` gives the hooks `prepare-commit-msg` and `commit-msg` the index of
  the commit also when the repository has no `pre-commit` hook; `GIT_INDEX_FILE`
  named a file that did not exist. A `post-commit` hook that cannot be started
  no longer takes the commit back.
- `accounts.remove` keeps a home directory that belongs to another account, such
  as `/usr/sbin` of the system account `daemon`.
- A pattern of `sandbox.diff_exclude` and of `sandbox.changes` with `**` that no
  `/` follows, such as `**.pem`, matches as described, and a pattern with many
  `*` no longer takes exponential time.
- `undo` of a run in a script or in `steps` brings back the links, names and
  attributes as well. The names of one file stay one file after `undo`, `redo`
  and a rollback, also when two runs removed them.
- `session.changes` leaves out what `undo` brought back and states the
  operations that `trash.purge` removed.
- `undo` of a run brings back the symbolic links, the other names of a file and
  the attributes that the program changed. A change without a kept state is
  named in the note `rollback_partial`. Files of the trash are no longer listed
  among the changes of a session.
- `rm`, `rmdir`, `unlink`, `find -delete` and `Remove-Item` without `-Recurse`
  no longer remove a directory with its content. `remove` takes `recursive`
  (default `true`); with `false` a directory that holds other entries ends with
  `E_ASSERT` before any change.
- `E_NOT_FOUND` offers no program that changes or runs something on another
  path; the nearest path stays in `found`.
- `E_UNKNOWN_PARAM` and `E_UNKNOWN_FIELD` offer another parameter or field only
  for a name that is near the written one.
- `undo` without a number in `nurt script` takes the last operation of the same
  run of the script and not that of another program.
- A layer whose commit was undone and redone counts as committed.
- `write`, `edit`, `replace`, `insert` and `patch` note `read_only_written` when
  they change a file that no account may write.
- `when (exists "/p")` and `not (exists "/p")` test the path; they ended with
  `E_UNKNOWN_COMMAND`.
- The length of a `read` with `budget_chars` follows that budget and not the
  `limit` of the call.
- The text of a result narrowed with `fields` or `select` states no values that
  the call left out and keeps every field that it named.
- `E_PATCH_REJECTED` says when a hunk is tied to the end of the file.
- `git.log` on a path outside the repository names the log of the repository as
  a next step and not as a fix.
- On Windows a word of `run` with a leading slash is a switch (`ipconfig /all`,
  `cmd /c`), the output of a call with `run` closes when the program ends and
  not after 60 s, and errors of the file system write paths with `/`.
- `undo`, `redo` and `session.changes` read the record of an operation once for
  all its files. The time grew with the square of the number of files.
- A construct that fails lists in `irreversible` and in `not_rolled_back` only
  the parts that reached their effect. A chain whose first part did not find its
  target reported an external effect of parts that never ran.
- `Remove-Item <file> -WhatIf` and every other PowerShell line with `-WhatIf`
  changes nothing: the corrected program carries `preview: true`. The report
  named the preview, but the change was applied. A `-WhatIf` inside a control
  statement ends with `E_UNCORRECTABLE`.
- The readings of a sentence with several meanings have the identifiers `c1`,
  `c2`, …, and `accept` runs the chosen one; it ended with
  `E_EXPIRED_CANDIDATE`.
- The fix of `summarize` for numbers written as text names `number` unless
  every value is a whole number; it named `int`, which refuses a fraction.
- The command line (`--verbosity`) and the settings of a session accept
  `verbose` as `detailed`, the name that the notes of a report use.
- The call parameter `fields` keeps only the named fields of the record `exec`
  of a `run`; it narrowed only the rows of a reading program. A run that holds
  none of the names is left whole.
- `nurt migrate` and the correction of bash read the files of
  `for f in "$dir"/*.log` from the directory (`each (find @dir glob: "*.log"
  …)`); the pattern became a literal text and the loop ran once on a name that
  is no file. A pattern with an expansion outside its directory is refused.
- The guide `large-results` reads the next page with a call that gives only
  `cursor`; it told the caller to repeat the program, which a call refuses.
- `let xs = [1, 2, 3]` and `let m = {a: 1}` hold the list and the map, not one
  record `value` around them: `len(@xs)`, `each @xs`, `@m.a` and
  `[...@names]` work on the elements.
- `session.summary` with `path` or `glob` counts only the operations of the
  files left in the summary; with `path` the section of commits lists the
  commits of a repository in the path or around it.
- A process ended by SIGUSR1 or SIGUSR2 has `signal: usr1` or `usr2`; it was
  `other`.
- The note `sandbox_conflict` of `sandbox.commit` counts and names a path once.
- `run` with `sandbox_exit: discard` names the paths that the program would have
  changed; it gave only their number.
- `undo` and `redo` show the difference and the numbers of lines of a text file
  in another encoding, windows-1250 for one; the file was reported as binary.
- The results of a failed program and of its cleanup (`on_exit`) carry the names
  of their own statements.
- A `run` with `privilege: elevated` that continues in the background runs to
  its end as a job of the account; the job was lost when the elevated process
  ended with its answer. The files of the job belong to the account from the
  start, so its result is readable the moment the job ends.
- `sql` reports a change of an attached database whose size and time stayed
  equal, so `undo` restores that file as well.
- On Windows `sql` with `write: true` takes a path or a base with the long-path
  prefix (`//?/C:/data/app.db`), as `write` does; it ended with `E_IO`
  (`invalid_path`).
- The library `libnurt` runs programs: its engine had no file system, no log and
  no services, so `run`, `history` and `space` ended with `E_UNSUPPORTED`.
  `nurt_correct` returns `ran` as the other interfaces do.
- An engine embedded in another program refuses elevated rights with the reason
  `embedded_engine` and never starts that program as the administrator.
- The bindings of .NET and Go pass a query of `history` given as text to the
  library, and `info` of the Python binding fails after `close`.
- `run` over input records (`batch`, `parallel`) keeps the outputs of the
  processes apart: an output without a line break at its end is separated from
  the next by one. The output of a single process is unchanged.
- `run` leaves the changes of other operations of the same session out of its
  list and its entry of the log, so `undo` of the run does not take them back.
- A directory that a program created, changed or removed is not counted as a
  file in the report of `run`, in the line of the observed changes, in
  `session.changes` and in `session.summary`.
- `retry` repeats a `run` that a stage follows (`run … retry: 2 |> select …`)
  and a `run` of `steps`: the changes of every attempt are detected before it is
  repeated; such a run was started once. A repetition that is withheld because
  the attempt changed files, or because its changes are not detected, is told
  in the note `exit_nonzero`.
- `undo` of a `run` that created a directory ends with `E_LOG_CONFLICT` while
  another program keeps a file in it; the directory was removed with that file.
  The log holds every file and directory that a run created, so
  `session.changes` and `session.summary` list them as well.
- `undo` and `redo` of a call without a session take the latest operation made
  without one and never an operation of a session. When there is none, the
  error names the newest operation, which is undone by its number.
- `sandbox.commit` compares a path with the state that the program saw: a file
  written shortly before the run, and a file that `undo` of an earlier commit
  put back, are no longer a conflict `changed_in_system`, so an undone commit
  can be made again. A change that keeps the size and the modification time of
  a file is a conflict.
- An operation with elevated rights writes its entry where the account keeps its
  log when `nurt-trash.anchors` or `nurt-trash.dir_name` is set; `history` and
  `undo` did not find the entry.
- The library `libnurt` delivers `exec.finished` once for every execution.
- `code.rename` counts the edits of the language server and those found by
  identifiers apart (`engine lsp 4 + syntax 3`), and notes a fallback only when
  it made edits.
- The report of a chain and of the other constructs counts the targets that
  their parts state, such as the layers of several `sandbox.discard`.
- `git.diff` between two revisions shows its changes while a merge or a rebase
  has conflicts.
- Every git command reads a relative path as relative to the root of the
  repository, the form it prints, or else to `base`.
- The git commands no longer count a note of the plan twice.
- `sandbox.changes conflicts: true` and `sandbox.list` find the conflicts that
  `sandbox.commit` refuses.
- `assert contains:` searches the content of a record (the output of a run, the
  text of a file or a line), not its command or its etag.
- `watch` reports a file that appears by the rename of a temporary file as
  `create`, also on macOS, where the two sides of a rename arrive as separate
  events; a rename there is one record with `from`.
- On Windows a program that is not in `PATH` is answered with the nearest
  program: the names are compared without `.exe` and the like.
- `space` on macOS reports the data volume, where the trash is, and no longer
  ends with `E_NOT_FOUND` because the system volume answers at `/`.
- `undo` of `git.init` and `git.clone` needs no `on_conflict`; a path that a
  later entry changed inside the repository is still a conflict.
- Files of HTML and its template languages (`html`, `htm`, `vue`, `svelte`,
  `astro` and others) are no longer checked as XML after a write; valid HTML5
  is not rejected.
- A relative path is resolved against the parameter `base` of the call in the
  options of `repeat`, `while`, `each` and `with`, in the defaults of `params`
  and `define`, and in a value given for a parameter of a script; these ended
  with `E_INTERNAL_CORRECTION` or `E_PATH_RELATIVE`.
- A corrected program with a regular expression that starts with white space is
  printed; it ended with `E_INTERNAL_CORRECTION`.
- `select` keeps the kind of a record that lacks one of its declared fields:
  the text view shows the records in one table and counts all of them.
- `link_target` of `list` and `find` is the target as the link stores it, as
  `info` gives it.
- The notable effect `keys_created` names every key that `set` created.
- `validate: reject` finds a new syntax error behind an earlier one in a file
  that already had a syntax error.
- `replace` and `edit` with an explicit `whitespace: normalize` take every
  occurrence that differs in white space only, as `search` does; the default
  keeps the precedence of exact occurrences.
- A program offered as the fix or as a candidate of a form error passes the
  static checks of its stages.
- Named capture groups of `search` are read as `groups.name` in `select`,
  `filter`, `sort` and `assert`.
- `E_KEY_NOT_FOUND` of `read` lists the keys of the nearest level that exists.
- `set` accepts `value: null`; a format without null (TOML, INI) refuses it
  with `E_UNSUPPORTED_CONSTRUCT` instead of `E_MISSING_PARAM`.
- The document commands keep a single-byte code page (`windows-1250` and
  others) of INI, environment and delimited files; a character that the code
  page cannot write is `E_ENCODING`.
- `replace` and `edit` keep the line ending of the last replaced line in a file
  with mixed line endings, and the difference in the report of `replace`,
  `edit` and `remove` is made from the text that is written.
- A script (`script: true`) with `undo` or `redo` runs every statement. When
  another call of the session wrote an entry at the same moment, the whole
  script was replaced by one `undo` that took back an unrelated change and
  reported `OK`. An `undo` or `redo` with elevated rights is resolved to its
  number only when it is the only statement of the program.
- The results of the statements of a script stay in the response when the
  script moves to the background or when the response also carries the results
  of finished jobs. The headings name the right statement after `each`,
  `when`, `while` and a call of a function, and `undo` and `redo` show the
  number of their entry.
- `undo` brings back a directory that a program started with `run` removed,
  with its permissions and modification time; it ended with `E_NOT_FOUND`. A
  failed step after such a program rolls back; it ended with
  `E_ROLLBACK_FAILED` and left no entry in `history`.
- `undo` of a removed directory tree restores the modification times of its
  subdirectories and keeps the hard links between its files and files outside
  of it.
- The preview of `undo` without a number, of `undo file:` and of `redo` lists
  the targets; it reported that nothing matched.
- `undo` without a number and `undo session: true` read only the entries of
  the session from the index of the account. On a log of thousands of entries
  they read the whole log for every session, and `nurt test` did not end after
  a failed test or a test that only reads.
- A conflict of `undo` with a later operation on a directory above the item
  names that operation, and `on_conflict: include_later` undoes it as well;
  the change was reported as made outside the log.
- `redo` of several changes of one directory no longer ends with
  `E_LOG_CONFLICT` below a directory with the setgid bit.
- The guide of the trash describes `undo on_conflict: partial` as it works:
  it restores what is left of a partial entry and does not skip a conflict.
- `undo` of a layer that created a directory with files and other permissions
  than the usual ones removes the files before the directory; it ended with
  `E_STALE`. Its `redo` brings the directory back before it reads the
  attributes; it ended with `E_NOT_FOUND`. `redo` of a commit that put a
  directory in the place of a symbolic link no longer reports the files of the
  linked directory as conflicts, and `redo` of an operation that removed a
  directory and made it anew no longer reports the files that the undo brought
  back. An operation that changes entries of a directory and then moves or
  removes the directory can be undone; the entries were reported as deleted.
- A trash of thousands of entries no longer turns itself off. The expiry
  review at the start of a program reads every entry; when it took longer than
  6 s, the trash counted as stopped (`trash_inactive`), and changes needed an
  approval and could not be undone. The review now runs on a thread of its own
  at most once a minute, up to eight threads read the entries, and the one
  program that begins it waits at most 2 s for it after its result is written;
  the wait doubles only when the end of a program cut the last review off.
  `undo` and `redo` read the entries that they restore and the newer ones, and not
  the whole trash; `undo to:` fails with `E_TRASH_EXPIRED` for an entry over the
  limits that the review has not reached yet, and an old entry of a session that
  still works is not expired by its own undo. A change of at most 1% of the size
  budget does not read the trash either: the budget, now set by default, made
  every change of an existing file wait for it.
- An entry of the trash with a directory whose mode closes it to the account
  (`0555`, `0000`), such as a release that a deployment made read-only, can be
  released. It could not be removed when it expired, and the error stopped the
  review: no entry after it expired, the trash grew, and the trash of every new
  process did not start. An entry that cannot be removed no longer keeps the
  others from expiring.
- An entry whose removal the end of a program cut off is removed by the next
  expiry review. It stayed in `reap/` of the trash with all its content, was not
  counted, and nothing removed it.
- A trash that did not start is started again every 5 s with the next request; a
  server ran without the trash until its end. The error of the start is in the
  `detail` of the irreversible effects, in the field `problem` of `log.status`,
  in the detail `trash_problem` of `E_APPROVAL_REQUIRED` and in the audit log.
- The change tracking of a run, `watch` and `fs.watch` no longer follow symbolic
  links below the watched directory. In a tree whose links lead to each other
  the watcher kept a path for every way to a directory, and `nurt serve` took
  tens of gigabytes of memory.
- `remote.run … sandbox: true` works on a host without `nurt`: the temporary
  engine also runs the program inside the layer.
- `remote.run` puts the temporary engine in the first of `TMPDIR`, `/tmp`, the
  home directory and `XDG_RUNTIME_DIR` of the host that has the free space
  and runs programs. Before, a small `XDG_RUNTIME_DIR` or a mount with
  `noexec` made every call to such a host fail. A host without a place ends
  with `engine_no_place`, and a failed upload leaves no directory.
- `remote.run` recognises that a Windows host has no `nurt` in every language
  of the system, also when `cmd.exe` ends with 1, and then uploads the
  temporary engine.
- A cancelled call over WinRM closes its shell on the host, which ends the
  program there; before, the cancellation also stopped the message that
  closes the shell.
- A run in a layer that was killed at its start no longer blocks the next runs
  in the layer: every run writes its description under its own name.
- The processes recorded for a layer no longer show the password of
  `sshpass -p`, of `curl -u` and `curl --proxy-user`, and the values of
  headers such as `Authorization` and `Cookie`.
- A trash that `volumes.json` names under two paths of one directory is
  listed once, so `undo on_conflict: merge` and `log.status` no longer see
  two entries of one operation.
- Entries of the log made before the state directory moved belong to the
  account again, and entries of a state directory that no longer exists
  expire after one day, so the log does not grow without end.
- The trash no longer grows without a bound while a session works. The step and
  age limits spare only the newest 500 entries of a session that has not ended
  (new key `nurt-log.session_max_ops`), and `nurt-trash.max_size` is by default
  `10%` of the volume, at least 2 GiB and at most 50 GiB, instead of
  `unlimited`. One operation larger than that budget needs an approval unless
  `nurt-trash.oversize` is `keep`.
- `trash.space` reads the manifests of all volumes once, on up to eight threads,
  instead of twice for every volume, and asks for the state of the space service
  before it reads them; a large trash was reported as `service_down`.
- Short binary content with a zero byte, such as `\0one`, is no longer taken for
  UTF-16 text; a short text in a Latin, Greek or Cyrillic alphabet still is.
- `log.status` counts as entries of active sessions only those that can still
  be undone.
- `redo` that finds later changes offers `on_conflict: merge` or the undo of
  the later operations, not `force`, `restore` and `include_later`, which it
  does not take.
- `move` to another volume makes a named pipe anew instead of refusing the
  tree that holds it; a device or a socket is still refused.
- `undo` of a removed directory counts a symbolic link without bytes, as
  `remove` does.
- `run … watch: []` turns the detection of changes off.
- `code.symbols` gives the signature of a Python function without the comment
  that follows it.
- `next` takes the size of a part of text from `budget_chars` of its own call,
  and a text whose first line is short and whose next line is long is cut
  inside the long line instead of after the short one.
- `|> head -2` and `|> tail -2` are read as `first 2` and `last 2`; after
  `read` and `run` they count lines. They ended with `E_INTERNAL_CORRECTION`.
- `analyze.format` finds the project from its paths as `analyze.check` does,
  a path outside the project is an error instead of an empty result, and
  `go.mod` marks a project of both.
- `accounts.password` on Linux records that the account is unlocked, as
  `chpasswd` leaves it, so the check after the change does not fail.
- `help` names the topics `literals`, `regex`, `numbers` and `names`, to which
  errors of the lexer point, and gives the text of each topic.
- `remote.engine_max_bytes` is 512 MiB by default, more than the size of the
  engine that is sent.
- A program in a layer of the mode `rootless_fuse` writes below directories
  of other accounts and in a directory of another group of the account; every
  write failed before with the store in memory.
- With `sandbox.mode = "auto"` a run in a directory of another group of the
  account, or below one, takes `fuse-overlayfs`, because the kernel copies no
  entry of a group that the layer does not map.
- A program in a layer of the mode `rootless_fuse` reads a directory whose
  access control list names an account or a group outside the layer.
- `sandbox.commit` keeps the group of a changed file and gives a new file below
  a directory with the bit setgid the group of that directory; the files took
  the group of the account. A new directory with the bit is committed as an
  ordinary entry; an empty one stayed pending with `special_permission`.
- `sandbox.commit` replaces a file whose content and permissions changed, a
  link with another target and an entry that the program replaced by one of
  another kind, such as a file by a link; the commit ended with `E_STALE` or
  `E_EXISTS`. The kind conflicts only when the system changed it since the run.
- The view of a layer shows a bind mount of a part of a file system also when
  the whole file system is mounted deeper (`/srv` of `/mnt/data`, a btrfs
  subvolume at `/`); it showed an empty directory and lost the writes in it.
- A layer hides the paths of `sandbox.mask`, the state directory and the
  runtime directory also behind a symbolic link and at every mount point that
  shows them, and does not start when one stays visible. An agent of SSH whose
  socket lies in `/tmp` or in the home directory no longer hides the whole
  directory.
- The mounts below a read-only mount and below `/sys` of a layer, such as
  `/sys/fs/cgroup`, are read-only too, and a mount that cannot be made
  read-only is not shown.
- An attempt of a layer to connect to `::ffff:127.0.0.1`, `0.0.0.0` or `::` is
  recorded as local and `allowed`.
- `sandbox.commit` keeps the files of a directory that the program removed and
  wrote again (`rm -rf dist && build`). A file written again with the same
  content was no entry of the layer, and the commit removed it from the system
  with the rest of the old directory. The layer now lists every file that was
  not written again as a deletion, and only those are removed.
- `sandbox.commit` puts a directory in place of a symbolic link with all its
  files; the files that the directory behind the link holds with the same
  content were missing, and the others ended with `symlink_in_path`.
- `sandbox.commit` never writes an empty file for an entry whose content could
  not be copied into the layer; it ends with the conflict `content_not_kept`.
  The copy of a file whose name is not UTF-8 is found.
- `sandbox.commit` writes below directories that the program left read-only
  (mode `0555`), new ones and those of the system: a directory of the account
  is opened for each change and gets its mode back. `undo`, `redo`, the
  rollback and the recovery after a crash do the same, and a read-only
  directory itself can be moved into the trash and back. The commit ended with
  `E_PERMISSION`.
- `sandbox.changes` shows the difference of text in every known encoding, not
  only in UTF-8, and does not open a path of the system that is no regular
  file.
- An operation that replaces an entry by one of another kind replaces a link
  itself instead of the file that the link names: `copy` with
  `on_conflict: overwrite` over a link, and a Git command that changes a link
  into a file. `undo` of such an operation removes the directory or the link
  before it brings the file back, and no longer writes through the link.
- `move` of a directory to another volume no longer warns with `size_shrunk` or
  `file_emptied`: the size of a directory says nothing about its content. A
  renamed directory is counted among the directories of the targets, not among
  the files.
- A sentence that removes files gives no program when it holds a condition
  that the program does not write (an age, a number, an exception, a
  negation); the offered program removed every file of the name.
- The ready programs of an error write a relative path as an absolute one only
  where the program keeps its meaning; a pattern or a replacement of `replace`
  that equals the name of a file was changed too.
- A layer with `sandbox.mode = "rootless"` names a working directory of another
  group in the note `partial_isolation` (`foreign_owner:<path>`): the kernel
  refuses the changes in it, and only the program reported `EOVERFLOW`.
- A layer no longer records an entry that another process of the host created
  or removed during the run as deleted or created by the program.
- `remote.run … sandbox: true` runs the program in a copy-on-write layer
  `sb<N>` of a Linux host over ssh: the installed engine runs it under
  `run … sandbox: true`, every write waits in the layer, and the result gives
  the note `sandbox_pending` with the layer and the calls `sandbox.changes`,
  `sandbox.commit` and `sandbox.discard` for it on that host. `approve_remote`
  reaches the program inside the layer. The call is not marked irreversible;
  `sandbox` with WinRM or `dry` gives `E_PARAM_CONFLICT`.
- `remote.run` shows what the remote program changed: the remote engine answers
  with its report at verbosity `normal` instead of `quiet`, and its changes
  join the local result with the difference of their content, named
  `ssh://<host>/<path>` (`winrm://` over WinRM). The result gave only the
  number of changes before.
- The corrections that changed only the form of a program (quotes,
  separators, letter case, white space) are one line below verbosity
  `detailed`: `corrected: 2×L07 quotes, 1×L03 case`, without `ran`. A
  correction of a path, of the name of a command or of a parameter keeps its
  own line and `ran`.
- A notable effect is one line at the verbosities `quiet` and `normal`, in
  every call: the code, the first target, the count and the short effect (the
  first clause, the first case of a list, at most 100 characters). The further
  entries of one code are counted as `+N more`, and the block names
  `verbosity: verbose` and `help "<code>"` for the full text. `help` now
  answers the codes of notable effects with their meaning and default severity
  (`help "sandbox_conflict"` answered `E_UNKNOWN_NAME`).
- The programs of an error (`fix`, `next` and the candidates of
  `E_AMBIGUOUS`) name absolute paths: a quoted relative path that exists under
  the call parameter `base` is written as the absolute path, so that the
  program can be sent again without `base`. Patterns, replacements and names
  stay as written; the shorter relative form remains only in the columns of
  tables, changes and diffs.
- A table of records in the text format names the fields that its short view
  leaves out: `+2 fields hidden: threads, command (select or verbosity:
  verbose)`. The fields were left out silently, so a caller did not know that
  they existed. The JSON form always has every field, and `verbose` is read as
  the verbosity `detailed`.
- A cut text ends only at the end of a line: the last line that fits in the
  budget, else the first line when it ends within twice the budget; only a
  longer line is cut between characters. A cut list of records starts with
  `shown 50 of 120` instead of `matched 120 · shown 50`. `search` gives every
  line of a match whole by default (`max_line: 0`, was 500), because the line
  is the content of the result. A line end in the first half of the budget
  did not end a part, so a part could end inside a line.
- `http.request … as: markdown` and `as: text` keep the content of a page
  whose layout wrapper has a BEM modifier naming a side part, such as
  `page-shell--with-toc`: the modifier is no longer read as noise, and a block
  that holds at least two thirds of the text of the content is kept whatever
  its class. The page of the task benchmark gave its introduction only, three
  paragraphs of 57 KiB.
- `remove … check_references: true` and `rename … check_references: true`
  match the name without its extension only for a module imported without it
  (`import calc` for `calc.py`, `mod helpers;` for `helpers.rs`) and report
  the symbolic links and junctions that point at a removed or renamed entry as
  `link -> target`. The stem of every name was matched, so removing
  `notes.txt` reported each line with the word `notes`, and a link left
  dangling was not reported.
- `parse` gives a captured number as a number: `8080` and `-7` are `int`,
  `0.25` is a `number` and `1.50` keeps its digits as an exact decimal, so
  `filter port > 1024` and `sort` compare numbers. Captures that are not
  written as a JSON number stay text (`007`, `+1`, `1.2.3`). Every capture was
  text, and a comparison with a number needed a conversion.
- Parameters of similar commands have the same names: `compress` takes the
  format as `format:` instead of `algorithm:`, `git.clone` takes the target
  directory as `into:` instead of `to:`, as `copy` and `move` do, and
  `decompress` takes `into:`, an existing directory for the restored files
  (default: the directory of each file). The old names are corrected to the new
  ones. `code.rename` written with the path first (`code.rename "/src"
  "newName"` or `code.rename "/src" to: "newName"`) binds the path to `path`
  instead of failing with `E_ARITY`. Each of these forms cost one more call.
- `git.commit … all: true` stages the changes of the tracked files only, as
  `git commit -a` does; untracked files stay out of the commit and are added by
  naming them in `paths`. It also staged every untracked file that was not
  ignored.
- A text cut to `output.budget_chars` ends with one line that names one file
  with the full text and one call: `[shown 120 of 301 lines, 4000 of 10001
  chars · full: <state>/results/continuations/c1.txt · next]` (in Polish
  `[pokazano … · całość: … · next]`). The file is removed with the
  continuation. The line named two calls (`more: next, the rest: next all`) and
  no file, so a host that wanted the whole text cut it again with its own
  overflow file.
- `network.ping` rounds the round-trip times to 0.001 ms (1 µs) instead of
  0.1 ms, so a round trip on the loopback interface (about 0.03 ms) is no longer
  reported as 0.
- `schedule.create … run_now: true` counts the run it starts in `max_runs`:
  `run_now: true max_runs: 1` runs the action once and completes the schedule.
  The run of `run_now` did not count, so the schedule ran a second time at its
  first run time. A manual run (`schedule.run`) still does not count.
- `run … watch: []` turns the detection of changes off: no directory is
  scanned or watched and the result has no `detection_scope` note. The run
  reported `tracking: events` with the note "changes are detected only in ;
  …", which named no directory.
- A long-running engine (`nurt serve`, the MCP server) no longer holds every
  paged result in memory for the lifetime of its cursor (`output.spool_ttl`,
  1 h): a result written to the `results` area of the state directory is read
  from disk by the next page, and only a result that cannot be written stays in
  memory. Each result longer than one page was kept whole in memory as well as
  on disk, which added to the growth of the memory of a server that ran for
  days.
- The correction of commas between the arguments of a stage (`L15`) removes
  every comma of the stage in one repair, so `select pid, name, memory, user,
  threads` runs as `select pid name memory user threads`. Each comma took one
  of the 3 repairs of a statement, so a stage with more than 3 commas failed
  with `E_SYNTAX` and the candidate removed only the first comma. The help
  topic `corrections` names the limit of 3 repairs per statement.
- `git.stage` reports the lines it stages: the field `index` of the `effect`
  record and the change of the index file count the files whose entry changed
  and the lines added and removed, as `git diff --cached --numstat` counts
  them. They counted the changed entries as added lines (`+1 −0` for any
  modified file) and gave the number of all entries of the index as `files`.
- `test.failed` with the base of the session repeats the run in the directory
  of the earlier run: the base filled in `path` by default and the repeat ran
  in the base, while only a `path` written in the program now overrides the
  directory of the run. Without `run_id` the base narrows the search to runs
  in directories below it instead of runs in the base itself.
- A correction of an unknown parameter name could choose a parameter that a
  positional argument already gives: `remote.exec "server" line: "hostname"`
  offered `host: "hostname"`, which moves `"server"` to `command` and runs
  `server` on the host `hostname`; `git.clone` offered `url:` for the target
  directory in the same way. The correction and the candidates of
  `E_UNKNOWN_PARAM` now choose only among the parameters that the call does not
  give yet, by name or by position, and two names of one call are never
  corrected to the same parameter.
- The EBNF blocks of the grammar page of the specification (26 blocks in
  English and Polish) are highlighted: the website carries a TextMate grammar
  of the ISO 14977 notation (`website/src/lib/markdown/ebnf.tmlanguage.json`)
  for rules, terminals, tokens, comments and operators, where Shiki left them
  as plain text.
- The website states the versions and counts of 0.1.13 where it still gave
  those of earlier releases: the syntax trees and the bound tree have the
  version 1.2 (Engine, Protocols), the current version is 0.1.13 (About,
  Versioning), and the coverage table of the trash is
  `tables/log-coverage.toml` with 322 rows, 138 of them `full`
  (Reliability). The Polish pages are written in a formal register
  throughout, with one term for each concept: "dziennik operacji" for the
  log, "kosz" for the trash, "rejestr zmian" for the changelog, "biblioteki
  językowe" for the bindings and "skutek" for an effect.
- `distinct`: the stages after it know the field `count` that it adds, so
  `select`, `filter` and `sort` take it; they refused it with
  `E_UNKNOWN_FIELD`.
- Sentences: a size written as a number and a unit word (`1 KiB`) filters the
  files, `.log` after the word for files means the files of the extension, a
  sentence that removes files gives a removal instead of a search, and a
  program that changes the world is offered as a candidate for `accept` and
  never run from a sentence.
- `privilege: elevated` without the approval of the call stops with
  `E_APPROVAL_REQUIRED` before a backend such as `sudo` starts, also for a
  program that only reads; `list "/root"` ran through `sudo` with
  `approve: false`.
- The text of `session.changes` shows only the columns that its rows have,
  so a `select` gives fewer columns.
- A preview of `each` with `parallel: N` tells that the run runs the
  iterations at the same time when it does; it said that they ran in order.
- `watch` leaves out the temporary files of the atomic writes of Nurt
  (`.nurt-tmp-*`) and reports their rename onto the target as a `modify` of
  the target, so `count: 1` returns the event of the file.
- A missing `path` is filled from the last file the session changed outside
  the `.git` directory of a repository.
- The kind of a program that only reads is its last pipeline: `let … find`
  followed by `evaluate` is `evaluate`.
- `git.merge` names a file that the merge adds as `create`.
- `git.show` takes `paths` and `file` relative to the root of the
  repository, as `git.stage` and `git.commit` do.
- `help search` matches the forms of an inflected word by its stem:
  `zmiana uprawnień` finds `attributes`.
- `nurt serve`, `nurt mcp` and `nurt lsp` keep two memory arenas on Linux
  with glibc, unless the environment sets `MALLOC_ARENA_MAX`, so that the
  memory freed by the requests is reused instead of growing to gigabytes. The
  programs that they start keep the environment without that variable.
- The page Mark, colour and type gave the stream of the drawings S16 and S24
  as 2.00 and 2.11 px; the specification of the identity gives 1.50 and
  1.75 px, which the plate of the small drawings now reads.
- `check-markup.mjs` read an svg element placed inside another one as the
  end of the outer element and reported its remaining shapes as text in angle
  brackets; it now ends an svg element at its own closing tag and knows every
  filter primitive of SVG.
- An update of the Windows setup left the files of the earlier version that
  the new one no longer has: the documentation folder of an earlier version,
  files outside any setup log and the setup log of the versions before 0.1.10
  (`setup-journal.jsonl`) stayed in the installation folder, and an earlier
  installation without a readable setup log was overwritten with the default
  choices. The update now moves the whole earlier installation to
  `<root>\backup` first, independently of its setup log, so that the folder
  holds exactly the new version, and an installation without a readable setup
  log keeps the choices that its files show.
- The temporary files of atomic writes that a stopped process left
  (`..nurt-write.<pid>.<n>.<clock>.tmp` on Windows, `.nurt-write.<pid>-<n>-<clock>`
  on Linux, `.nurt-write.<pid>.<n>` on macOS) stayed in the state directory of
  the account (`%LOCALAPPDATA%\Nurt`) and in the trash directories for good. The
  expiry pass at the start of a program and `trash.purge` now remove such a
  file once it is older than ten minutes, at most 512 per directory and pass.
- A sentence about the current release in a file that keeps the versions of
  earlier releases (`HISTORICAL_FILES` of `tools/release/bump_version.py`)
  carries the mark `<!-- current-version -->X.Y.Z<!-- /current-version -->`:
  the version step raises every mark outside the test data, and
  `bump_version.py --components --expect X.Y.Z` of the release readiness names
  every mark that names another version. `docs/integrators/README.md` named
  release 0.1.12 in the 0.1.13 documentation.
- The version step changed every whole word of the previous version, so a
  sentence about an earlier release moved forward at every release: the
  `since:` line of `context` and `join` named 0.1.14 instead of 0.1.10, the
  section `[journal]` was said to be used up to 0.1.14 instead of 0.1.9, and
  the allow lists of the commit and hygiene checks, the activity measurements
  of `bench/activity` and the README named the release in which they were
  written as the current one. These texts name their releases again, and
  `bump_version.py` keeps the front matter line `since:` of a command page.
- The Polish documentation says what the program of this release does: the
  defaults of `run` (`head`, `tail`, `max_bytes`) and of `edit`
  (`on_missing: error`), the budget of a response in `next` and `read`, the
  scope of `trash.purge`, the paths that a `run` watches, the check of a
  release, and the setup with the previous version. The guide `trash-undo`
  describes `partial` and `E_LOG_PARTIAL` as the program treats them, the
  headings of `spec/node.md` and `spec/node-engine-benchmark.md` are back, the
  anchors of the Polish `records.md` work, the cheatsheets have the rows of
  assignments, `export`, `$$` and brace expansion, and the variable
  `NURT_NPM_SCRIPTS`, which the program does not read, is gone.
- `archive.extract` with `on_conflict: overwrite` replaces a file at the path
  of a hard link and a symbolic link with another target; it refused both, so
  an archive with hard links could not be extracted a second time.
- `git.worktree` refuses a new branch above or below an existing one (`a` and
  `a/b`) with `name_conflict`, also when the existing branch is packed, and
  takes the place of the empty directory of deleted branches. Its state token
  covers loose branches with `/` in the name, new executable files follow the
  umask, and a missing working tree is found through a link above it.
- `code.rename` refuses `symbol` records with different names, which all
  received the one new name, and quotes the paths of the programs that it
  offers for an ambiguous symbol.
- The translation of bash reads every escape of `echo -e` and `printf`
  (`\e`, `\a`, `\x41`, `\0101`, `\u0142`, `\c`), joins the lines of an unquoted
  here-document that end with a backslash, and refuses a second output
  redirection instead of ignoring one.
- On Windows a change of the ACL of a link changes the link and not its
  target, as the other metadata.

## [0.1.13] - 2026-12-18

### Added

- The website counts visits with a self-hosted, cookie-free Umami installation
  (`website/config/analytics.ts`): the counting script and the collection point
  are served from the own domain of the site under `/_stats/`, the script is
  present only in the production build for `nurt.danaco-group.pl`, honours Do
  Not Track and needs no consent banner. The privacy page describes it in both
  languages, and `check-links` leaves the path `/_stats/` to the web server.

### Changed

- The full check of a release (`release-check.yml`) runs once per release,
  only on request on a branch `release-X.Y.Z`: the pull request
  `release-X.Y.Z` → `main`, a change of the release branch and a merge of a
  fix into it start nothing, and `ci.yml` and the workflows of the Go, Python
  and Java bindings run only inside it. Its first job stops the run within
  minutes when a pull request into the release branch is open or the new
  script `tools/release/release_ready.py` finds the work of the release
  incomplete: the versions of the components, the dated section of the
  changelog, the version, the date and the revision of the website and the
  first entry of its release pages. The release command runs the same checks
  as its new step `readiness` before it opens the pull request into `main`,
  and then starts the check itself.
- The website describes release 0.1.13: the version, the date and the
  revision of `website/config/site.ts`, the releases page with the entry and
  the section of the release, the status page, the product overview and the
  pages that name the current release, in English and in Polish. The pages
  of quality, testing, engineering standards, supply chain and contributing
  describe the release check that runs once per release, which the tag and
  the merge into `main` wait for; they said that the full run is started by
  hand and does not hold the release.

### Fixed

- `undo … on_conflict: force` of a removed directory tree, or of a rename whose
  old name another program used again, keeps the entry found at the address in
  the undo entry and restores the operation; the undo failed with `E_EXISTS`
  (`preserve failed` or `rename failed`) and changed nothing. A redo of the
  undo brings the entry of the other program back.
- The website writes the number of commands and of command groups in its
  sentences from the repository at build time (`website/src/data/facts.ts`):
  the home page, the product and command landing pages and the documentation
  hub said 230 commands in 11 groups while the catalog has 231 commands in 22
  groups. The interface dictionaries use the placeholder `{commands}`, which
  the documentation pages fill in.
- `tools/release/bump_version.py` raises the version of `website/package.json`,
  which `website.yml` writes to the file `RELEASE` of the site, and the check of
  the versions of the components (`--components`, part of the preflight of a
  release) reports a website version that differs from the version of Nurt.
  The site of release 0.1.12 was built with the version 0.1.11 and the release
  host refused to publish it.
- `write "/dev/null"` and other writes to a special file that does not support
  synchronization end with `ok`; the synchronization returned `EINVAL` (22),
  which ended the write with `E_ROLLBACK_FAILED`.
- `|>` after a construct (`each`, `when`, `repeat`, `steps`) is the syntax
  error `pipe_after_statement`, which says that a construct passes no records
  on; the message no longer read "expected … `|>` …, found `|>`".
- The adversarial correction cases no longer use the typo `srt`, the name of a
  program installed on some systems: a bare word that names a program of the
  search path runs it, so the case depended on the machine of the run.
- `nurt doctor` shows the file named by `NURT_CONFIG` and a check
  `configuration keys` that fails and names every key the format does not
  define (for example the typing error `scope.free_dirz`) with its file; the
  engine ignores such a key, and it was reported nowhere.
- `README.md` lists the macOS archives of release 0.1.12; it said that macOS is
  built from source.
- The documentation of `nurt ast` says that the argument is the program text
  itself, not a file path as for `check` and `fmt`, and that a file is given
  with `-` on the standard input.
- The entry `git.stage`, `git.restore`, `git.commit` and `git.review` of 0.1.12
  is exact about `base`: without `cd` or `git -C`, a git command with only the
  call parameter `base` is `E_UNCORRECTABLE` whose `fix` holds the corrected
  command for the repository of `base`; the repository is offered, never
  chosen.
- An append to a special file (`write "/dev/null" "x" mode: append`) ends with
  `ok` and an irreversible change without a hash of the state after it; the
  hash read the device back, which `/dev/null` answers with `ENXIO`.
- A bare word that is the name of a parameter, a function parameter, a loop
  variable or a `let` (`search pattern "/src"` under `params { pattern: text }`)
  is `E_UNCORRECTABLE` that offers `@pattern` and `"pattern"`; it was read as
  the text `pattern`, and `nurt check` did not report it.
- The help of `repeat` says that a loop whose changes are rolled back ends with
  `E_ROLLED_BACK` whose cause is `E_LIMIT`.
- `replace`, `edit` and the other commands that change text through a link
  change the file the link names, as `write` does; they ended with `E_STALE`
  every time, because the tag of the link was checked against the file it
  names, and `fix` repeated the same program.
- Relative paths resolved against the call parameter `base` (rule `L23`) no
  longer count against the correction budget; a change with more than four
  of them ended with `E_AMBIGUOUS`.
- The help of `each` says that `parallel: N` applies to an atomic loop and that
  with `atomic: false` the block runs in order.
- `session.summary` honours the time limit and the cancellation of the call
  while it reads the files of a long session and while it summarizes them; a
  session of thousands of changed files ran on past `timeout`.
- The result of a `run` job delivered with the next answer keeps the `diff`,
  `diff_context`, `max_chars`, `budget_chars`, `fields` and `limit` of the call
  that started it.
- A content shortened by `max_chars` is no longer marked
  `[no line ending at the end]`: the cut says nothing about the end of the
  file.
- A key of a configuration file that the format does not define, and a key
  ignored at its level, are reported once for each session with the notable
  effect `unknown_config_key` (warning) or the effect of the ignored key, with
  the key and its file; `unknown_config_key` is a new code of the report.
- `jobs` no longer fails as a whole when the lock of one running job cannot
  be opened (a job that a process with other rights started); that job is
  read as its file says, and the other jobs are listed.
- `trash.purge` lists the entries of the volume once for the plan and uses
  that list when it applies; on a volume with thousands of entries it listed
  them twice and passed `run.wait`.
- The note `detection_scope` names the skipped directories as the watch
  scope, so a list of several directories no longer reads as one directory
  that "holds" the entries (English and Polish).
- Conformance cases no longer share the trash and the command log of the
  account: the new key `nurt-trash.anchors` (variable `NURT_TRASH_ANCHORS`)
  names the directories that hold them, and the runner sets it to the
  directory of each case. A case with a 1 KiB limit no longer releases the
  entries of the cases beside it or of the account, and `undo` no longer
  waits behind the lock of the account.
- The size cases of `log/semantics` use budgets of 1 MiB, the smallest the
  size limit accepts, instead of 1 KiB, which `trash.limits` rejected; a
  snapshot entry may give `repeat` to form a large file from copies of its
  content. The step-limit cases make their changes without a session, since
  the entries of a session that has not ended do not expire by steps, and the
  history case accepts the `expires` field that `spec/records.md` defines.
- `undo` and `redo` run the expiry review that the operations since the last
  review made due before they read the entries, so an entry that later
  operations put over the step limit fails with `E_TRASH_EXPIRED` at once
  instead of staying undoable for up to the review interval of 60 seconds.
  The record of a review now holds the state observed before the review read
  the entries, and it measures the operation index where the command log
  keeps it: it read the length of a file in the state directory that does
  not exist when the command log lies elsewhere, so after one review no
  operation made the next review due for 60 seconds.
- `spec/report.md` marks the reason `job_output_removed` as reserved:
  `remove` on job records deletes internal state of the console and is not
  marked irreversible, as `docs/commands/jobs.md` and the mandatory case
  `exec/core/remove/job-irreversible` state; the log case now agrees.
- `retry` reports the changes of the retried program whose previous content
  was not kept as `previous_content_not_kept`, as `run` does.
- Log cases follow the documentation: a pin creates no trash entry, a session
  scope of `trash.limits` creates none either, an `options` request only
  reads, an entry partly undone by `paths` stays undoable for its remaining
  items, and `schedule.run` reports no `op` of its own.
- `undo` of operations that create a file and later remove or move it, in
  one operation or across several (`undo to:`, `undo session: true`,
  `undo file:`), no longer fails with `E_NOT_FOUND` (`preserve failed`); the
  file is removed again and the other changes are undone. An undo that brings
  back a removed directory, link or file in place of an entry of another kind
  that a later operation created at the same path removes the newer entry
  first: it failed with `E_EXISTS` or `E_IO`, and for a link it wrote the old
  content of the file through the link into the file the link named. The
  restores of one path run from the newest change to the oldest, also when
  removals and creations of the path alternate.
- `undo N paths: [...]` for paths whose changes are already undone reports
  `already_undone` with the state of the operation (`partial`) and a message
  about the paths; it said that the whole operation was already undone.
- Git commands and `info details: [git]` find the repository of a file given
  as the path, and of the `.git` file of a linked working tree, instead of
  reporting `E_GIT_NOT_REPOSITORY`.
- `git.switch create: true` on a branch without commits points `HEAD` at the
  new branch and keeps the index and the working tree, as `git switch -c`
  does, instead of failing with `E_GIT_REVISION`.
- `git.commit sign_off: true` and `trailers` add their lines to the trailer
  block as `git` does when the message ends with blank lines or a
  `(cherry picked from commit …)` line, instead of starting a new paragraph
  or repeating the sign-off.
- `git.switch` refuses a branch that another working tree has checked out
  with `E_GIT_REF` (`checked_out_elsewhere`), as `git switch` does, instead
  of checking it out twice.
- `replace`, `edit`, `insert`, `patch` and `remove` of lines accept the etag
  that `read` and `info` give for a path that is a symbolic link, in
  `if_match` and in the records of `read |> replace`; since changes are made
  through links they ended with `E_STALE` every time, and the suggested fix
  repeated the same program.
- `search` searches a file named through a symbolic link given as a path or
  as an input `entry`, as `grep` and `rg` do; such a link was skipped without
  a match or a notable effect. Links inside a directory are still not
  followed.
- `read` with several `lines` ranges keeps the last line of a file without a
  final line ending apart from the range read after it; the two lines were
  joined into one in `text`.
- `lines` and `search` number the lines of a `content` record read with
  several ranges (`read … lines: [3..4, 8..9]`) as in the file; they numbered
  them from 1, so `|> lines range:` picked other lines and
  `|> search |> replace` failed with `E_STALE`.
- A program started with `run` is no longer stopped with `E_CANCELLED` a few
  milliseconds after its start once the background job supervisor has been
  running for two minutes; the supervisor applied its own time limit to every
  run it hosted.
- An empty environment variable name given to `run` is reported as an empty
  name, without the advice to give a name without it.
- `watch` on Linux reports a rename within the watched directories as one
  `rename` record with `from`; it also gave a `remove` of the old path and a
  `create` of the new one, contrary to the documentation.
- A cron schedule in a time zone whose change to daylight saving time skips
  less than an hour, such as `Australia/Lord_Howe`, no longer loses a run
  that falls after the gap on the same day.
- A loop with `atomic: false` and a failed `try` block no longer list the
  changes they rolled back; nothing after a failed loop with `atomic: false`
  runs in the enclosing construct, and `repeat` with `atomic: false` keeps its
  iterations at its limit and ends with `E_LIMIT` instead of rolling them
  back.
- `each` with `parallel: N` no longer loses changes when an iteration holds a
  `try`, a chain or a loop with `atomic: false`: the iterations shared the
  savepoints of one transaction, so files reported as created could be
  missing while the status was `ok`. Such iterations run in order and the
  `loop` part says so.
- Numeric functions (`pow`, `shift_left`, `to_int`, `quotient`, `bit_not`,
  `round`, `sum`) report an integer result outside ±(2^53 − 1) as an
  overflow (`E_INVALID_VALUE`, problem `overflow`), as the operators do; they
  returned integers outside the range of an `int`.
- The help of the syntax describes the connectors `&&` and `||` instead of
  saying that a program has none.
- The background job supervisor no longer inherits the 120 s time limit of a
  call, which cancelled the runs it hosted once it had been up for two
  minutes.
- The report of a script with several pipelines counts their targets and no
  longer says `nothing_matched` when they changed something;
  `spec/report.md` describes the report of the program as it is: it has no
  changes and no `op`, which belong to the reports of the pipelines.
- `nurt doctor` reads an empty `NURT_CONFIG` as no file, as the engine does,
  and fails the check for a relative path. When the engine cannot be opened
  (invalid TOML, a missing `NURT_CONFIG` file), the table still lists the
  version, the configuration files and a failed `engine` check with the
  error, and the exit code is that of the error; only the error was printed.
- A key that a `[[programs.catalogs]]` entry does not define (`prioirty`) is
  reported as an unknown configuration key, for example
  `programs.catalogs[2].prioirty`, and `nurt doctor` lists it; it was dropped
  without a note.
- The adversarial correction cases no longer use the word `port`, the command
  of MacPorts on macOS; the case depended on the programs installed on the
  machine of the run.
- The translation of the bash `read` into a variable written as an expansion
  (`read -r "$v"`) or not as a name (`read 1x`) ends with `E_UNCORRECTABLE`
  and a hint, instead of `E_INTERNAL_CORRECTION`.
- Correction no longer ends with `E_INTERNAL_CORRECTION` for a path with a
  leading `//` (the root outside Windows), a `.` segment
  (`/home/user/./app`) or a `~name` relative path, for a count written as a
  text (`first "5"`), or for a text with an unknown escape in a pattern place
  that also has a valid escape (`search "\\\d+" …`), which is read as a
  regular expression. Such a text with a line break ends with `E_ESCAPE` and
  its raw-text fix, since a regular expression cannot hold a line break.
- A `while` loop written on one line (`while true { evaluate 1 }`) is read as
  a loop of the language; it ended with `E_UNCORRECTABLE` "shell syntax has
  no translation: do".
- `http.serve` answers a response that cannot be formed (a `status` out of
  range, a body above `max_response`, a `file` that cannot be opened) with
  `500` and the plain text `internal server error`, as a failed pipeline; the
  reason, which could name a local path, was sent to the client. It now goes
  to a `warn` log event and to `last_error`, and the request counts in
  `failures`.
- `patch` refuses a path of the diff below a link inside `root` with
  `E_INVALID_VALUE` (`problem: beyond_link`), as `git apply` does; it
  followed the link, so a diff could change a file outside `root`.
- `trash.pin` changes the pin file of a volume under the maintenance lock of
  its trash; two pins in separate processes at the same time could read the
  same file and the later write lost the pin of the other. A pin that waits
  for the lock longer than the lock timeout fails with `E_IN_USE`.
- `trash.purge` releases the entries that its plan selected and described;
  it selected them again at the release, so an entry committed between the
  plan and the release by another process was released without appearing
  in the result or in what cannot be undone.
- `git.status`, `git.diff`, `git.stage list`, `git.blame` and `git.review`
  note `filter_not_applied` only for the files they compare whose `filter`
  attribute names a filter driver that is not run, with the first file and
  the number of them. Any configured driver, such as a global Git LFS
  configuration, raised the note on every call, even in a repository whose
  files use no filter.
- `git.stage` with `action: add` stages a directory that holds another
  repository as a gitlink to the commit checked out there, as `git add`
  does, and notes `submodules_not_updated` for a repository the index did
  not have. `paths: ["."]` removed the gitlinks of submodules from the
  index, so the next commit deleted them, and an embedded repository was
  not staged at all.
- The call option `timeout: "0s"` is rejected with `E_ARG` (`zero_timeout`)
  before the program runs. It ended every call at once with `E_TIMEOUT`,
  while the watch of the limit took zero for no limit, and the
  specification gave zero no meaning.
- An instance with `nurt-trash.anchors`, such as a test harness or a
  sandbox that shares the state directory of the account, keeps its trash
  and its command log in the listed directories only. It used the trash
  directory that the account had recorded for a volume, recorded its own
  trash directories in the `volumes.json` of the account, listed the other
  trash directories of the account, and moved the sequence and the index of
  the account into the sandbox, so removing the sandbox removed them. The
  account also no longer keeps a recorded command log directory that is
  gone.
- Two state directories that share a trash no longer make an operation of
  one of them irreversible with `trash_error`. A transaction waited for the
  lock of a number that the other directory was using, lost it, and chose
  the next number, which the other directory was taking meanwhile; after
  eight such losses it gave up. A number whose lock another process holds
  now counts as taken at once when the trash names it with a marker or an
  entry; the lock of a number that the trash does not name is still waited
  for.

### Security

- Wasmtime, which runs the extensions and the Node bindings, is raised from
  51.0.1 to 51.0.2 together with Cranelift 0.138.2. The new version fixes
  RUSTSEC-2026-0691 (a nested Wasm entry on an async fiber got a fresh stack
  limit), RUSTSEC-2026-0692 (Winch `table.copy`, `table.fill` and
  `table.init` desynchronised the native stack pointer) and RUSTSEC-2026-0693
  (a garbage collection on another thread missed the Wasm stack roots).

## [0.1.12] - 2026-12-16

### Changed

- The release command builds and signs the Linux and Windows archives and the
  setup wizards on the machine of the release (`build-release.sh --release`,
  the keys of the signing configuration of the account) while the workflow
  `release.yml` builds only the two macOS archives on GitHub; the command then
  downloads the macOS archives, writes `checksums.txt` of every archive, signs
  it with the release key of the machine and publishes every file under the one
  tag. `release.yml` reads no secret, and the preflight of the release checks
  the local toolchain and keys (`build-release.sh --release --preflight`).
- The Windows setup no longer puts nurt in place of cmd, PowerShell, bash and
  Node.js unless asked: the option is off by default, the new switch
  `--interpreters` turns it on in the silent mode, `--replace-cmd` implies it,
  and a repair or an update keeps the choice of the installation before.
- `build-release.sh` looks for `clang` and the newest `clang-<major>` in
  `PATH` instead of `/usr/bin`, and the polls of `tools/release/github-runs.sh`
  can be changed with `NURT_GITHUB_APPEAR_POLLS` and
  `NURT_GITHUB_POLL_SECONDS`.

### Fixed

- The workflow `website.yml` installs Pagefind 1.5.2 before the build, so the
  search index of the site is built on GitHub as on the machine of the release.
- The job Format of CI also checks the formatting of the Windows setup, a
  crate outside the workspace, and its five files that had drifted from
  `rustfmt.toml` are formatted.
- The card "Write the first configuration" of the Windows setup says what each
  key changes: a line below the buttons of the language, the colours and the
  notation explains the key (`output.language`, `output.color`,
  `syntax.variant`), the notation states that nurt reads every notation and
  only writes and formats programs in the selected one, and the card says that
  every value can be changed in `nurt.toml` later. The group "How programs are
  written" is named "Notation of the programs".
- The Licence screen of the Windows setup no longer makes the reader scroll the
  whole text before Next is enabled: the Apache License, Version 2.0 needs no
  acceptance, the lead says so, and the line below the box says that LICENSE
  and NOTICE are also copied to the installation folder.
- The option "Run cmd, PowerShell, Node.js, sh and bash with nurt" of the
  Windows setup is named "Use nurt in place of cmd, PowerShell, bash and
  Node.js" and has one short line: what starts nurt and that the option is
  meant for a computer without those programs. "Replace cmd.exe (IFEO)" is
  named "Replace cmd.exe everywhere".

## [0.1.11] - 2026-12-15

The version 0.1.10 was merged into `main` without a release; its changes below
are released with the next version.

### Added

- The release command runs the steps after the publication
  (`tools/release/after-publish.sh`, also alone for a published release): it
  checks the signature of `checksums.txt`, the sum of every downloaded file and
  the Authenticode signature of the setup wizards and of `nurt.exe`, follows the
  winget workflow, sets the description and the topics of the repository from
  `.github/repository.json`, announces the release in GitHub Discussions,
  builds and checks the website of the tag (workflow `website.yml`), runs the
  program of the host of the release (deployment of the website and the search
  engines), opens the next release branch and reports the state of the
  repository in an issue.
- A smoke test of the result of a background job (`background_result` of
  `nurt-cli`): the result of the job in the answer `done` and in the answer of
  an error.
- The tests no longer depend on the host that runs them. The conformance
  corpus of the shell runs a case listed in `tests/corpus/HOST.txt` only
  where the host meets its requirement (the program `bc`; distinct
  modification times of a file and a directory made one after the other,
  which a file system in memory does not give), compares only the fact, not
  the text, of an error of `mkdir`, `touch` and `ln` (GNU and uutils word
  them differently), and starts each case with the default action of the
  signals `INT`, `HUP` and `QUIT`, which a test started under `nohup` or in
  the background inherits ignored. The differential test against `git` skips,
  with the reason, the scenarios whose `git` side runs `fetch` or `pull` with
  a `git` older than 2.48 (which does not set `refs/remotes/<remote>/HEAD`)
  and `rebase` with one older than 2.50 (which writes no `# <subject>` in its
  list of steps); Debian 13 ships `git` 2.47. A scenario without a Nurt side
  is not skipped, as nothing is compared in it. The test of `undo` after a
  `run` with `fds` (`run_descriptors` of `nurt-cli`) and the tests of
  `commit_line` and `steps_run_foreground` of `nurt-core` keep their state in
  the build directory: the log is not kept on a volume in memory, which `/tmp` is
  on Debian 13. The test of the 50 ms limit of a ping of the service repeats
  the ping up to 10 s until one meets the limit, as a busy host delays any
  answer.
- `run.denied_shells` (default `bash`, `sh`, `dash`, `ash`, the shells that Nurt
  replaces): `run` refuses to start a denied shell with the new error
  `E_SHELL_DENIED` before anything runs, also behind `env`, `sudo`,
  `timeout` and similar programs, with `shell: sh`/`shell: bash` and in a
  `line`; `fix` holds the program of Nurt for a line of `-c`. `[]` allows
  every shell. The description of the tool names `run line: "a | b"` and
  `run [...] |> lines` as the forms without a shell.
- The notable effect `approval_needed` (severity `info`): the preview of a
  critical command or of a run with elevated rights names that applying it
  needs `approve: true`, and the next step of the result is
  `preview: false approve: true`.
- The irreversible effect `remote_refs_fetched` of `git.clone`, `git.fetch` and
  `git.pull`: it names the repository whose references were written and the
  remote they came from. It replaces `remote_ref_updated` on these commands,
  which marked the source repository as changed.
- `git.stage`, `git.restore`, `git.commit` and `git.review` read a relative
  path in `paths` as a path inside the repository, also with the call
  parameter `base`; `git.stage <repo> action: add paths: ["."]` stages every
  change, as `git add -A` does, and the bash habit `git add -A` is corrected to
  it.
- `params { … }` of a script may be written on one line, with the parameters
  separated by `,` or by a space.
- The parameter names `op` and `operation` are corrected to `action`, and
  `title` and `name` to `label` in commands that have `label`.
- `code.languages` gives `server_name`: the name that the running language
  server reports in its answer to `initialize`.
- `http.serve` runs its `on_listen` pipeline once the server listens, so the
  pipeline can ask the server itself, and the result of the server has
  `on_listen` with the records of that pipeline.
- The error code `E_ARCHIVE_UNSAFE`: `archive.extract` with `strict: true` fails
  with it, extracting nothing, when a member resolves outside the target
  directory. The parameter `strict` is new; without it such a member is
  skipped.
- `archive.create` has the parameter `owner`: `preserve` (the default) stores
  the user and group ids of the files in a tar archive, `owner: root` stores
  0/0. The names of users and groups are not stored; zip and 7z hold no owner.
- `session.changes` and `session.summary` take a time in `since:`, besides a
  number and a text: the result holds the operations from that time on.
- `stop` given identifiers as a source (`stop 4242`) is still refused with
  `E_TYPE`, and the `fix` of the error holds the program that reads the right
  kind of record: `jobs "j1" |> stop`, `processes pid: 4242 |> stop` or
  `services "nginx" |> stop`, by the shape of the identifier; a list of mixed
  kinds gets one program per identifier.
- The record kinds `serve_request`, `serve_message` and `serve_listen` and the
  catalog key `input` of a parameter of type `pipeline`, which names the kind
  of the record the pipeline receives.
- `history` gives `expired_by: irreversible` to an operation that left nothing
  to restore, as an immediate `restart` or `disks.format`.

### Changed

- **Breaking:** `jobs "<id>"` of a job that ended with an exit code other than
  0, by a signal, a time limit or a stall has the verdict `OK` instead of
  `ERROR`: reading the job succeeded, and the first line states the state and
  the exit code of the job, with its output and errors below. A program run in
  the foreground keeps the verdict `ERROR`.
- **Breaking:** the records that `http.serve` hands to its pipelines `handler`,
  `websocket` and `on_listen` are of kind `serve_request`, `serve_message` and
  `serve_listen` instead of `map`, and the binder checks the fields the pipeline
  reads against the kind: a field the record does not have ends the call with
  `E_UNKNOWN_FIELD` before the server starts. Before, such a program started
  the server and the field was missing at the first request or message. Only
  the first segment of a path is checked, so `headers.authorization`,
  `query.page` and `json.name` bind with any key.
- **Breaking:** the default of `nurt-trash.max_age` is `24h` instead of `30m`,
  so the entries of the log can be undone for a day. The entries of a session
  that has not ended do not expire, and `history` gives in `expires` the end of
  the session when it comes later than the age limit.
- **Breaking:** after a change `assert count:` checks the number of targets of
  the change and `assert paths:` the distinct paths of its changes, when the
  record `effect` of the change states `targets`. Before, both counted the one
  record `effect`, so `replace "a" "b" in: "/f" |> assert count: 1` passed
  also when nothing matched, and a `steps` block with such a check was not
  rolled back. A target is an entry that the change altered; the number of
  replacements is checked with `expect` of `replace`. After a run of a program
  and in the stage `count` the records are counted as before.
- **Breaking:** `ls` with an argument and without a feature of the shell
  (`ls /srv/app`, `ls "/srv/app"`) is translated by the bash table (B13) to
  `list "/srv/app" hidden: false`, as a migrated script already was: `ls`
  hides the names that start with a dot. Before, the name alone was corrected
  (L06) to `list "/srv/app"`, which shows them. A form that the table does not
  translate keeps the correction of the name. Only `ls` changes: a word of
  the shell whose command changes the world (`rm`, `cp`, `mkdir`, `curl`,
  `gzip`, `gunzip`, `xz`, `bzip2`) and `head` and `tail` keep the correction of
  the name, so `rm "/x"` is still `remove "/x"`. The conformance cases
  `correction/bash/b13-ls`, `correction/names/b13-ls-quoted` and
  `correction/names/l06-rm-quoted` and the corpus case `bind-l06-0002` state
  the result.
- The automatic change detection of `run` names the directories it did not
  scan in the reason of `detection_scope`, and the notice is given once per
  session; a tree found to hold more entries than the limit is not scanned
  again for 10 minutes.
- `rename` with a pattern that is a whole name (`rename "calc.py" "kalk.py"`)
  renames only the entry of that name; the names that only contain it are
  listed as unchanged. `check_references` also reads the other renamed files.
- `patch` without `strip` removes the prefixes `a/` and `b/` of a patch made by
  `git diff`; `strip: 0` keeps them. A hunk whose old lines start at line 1 is
  tied to the start of the file, as in `git apply`, and the error says so.
- `sql` with several statements names the statement of each row in `table` as
  `statement N`.
- `schedule.run` returns the `schedule_run` record of the run when the action
  gives no output, and `schedule.run` and `schedule.history` take the label of
  a schedule as well as its identifier.
- The candidates for an unknown command of a group list the reading commands
  first; the expected names of an unknown field are the closest ones, with a
  name that the written word contains first.
- A program offered as a fix or a candidate is printed on one line, with the
  line breaks of a text written as `\n`.
- The result of `copy`, `move` and `rename` that skipped every target with
  `on_conflict: skip` says that the targets were left unchanged instead of
  `nothing matched`.
- The diff of `code.rename` shows one hunk per changed place instead of one
  hunk from the first change to the last.
- `replace` gives the notable effect `many_per_file` only for a file with
  more than one replacement, and `shown N` in the first line of a result counts
  the records shown.
- Rule 8 of the help names `erase` among the commands that need
  `approve: true`.
- **Breaking:** `erase` is a critical command: a call without `preview` needs
  the approval of the call (`approve: true`, command line `--approve`) and
  otherwise fails with `E_APPROVAL_REQUIRED` and removes nothing. The result of
  `erase` names the absolute paths of its targets.
- **Breaking:** the default of `on_conflict` of `archive.extract` is `error`, as
  in `copy` and `move`; pass `on_conflict: overwrite` for the former behaviour.
- The first line of the result of `archive.extract` says `skipped N unsafe
  entry` when members that leave the target directory were skipped.
- The result of `remove` of `line` and `match` records carries the `diff` of the
  file, as the results of `write`, `edit` and `patch` do.
- The first line of the report of an effect that a failed `verify` rolled back
  says how many files were restored (`restored N file(s)`).
- In a place of type `field` (the fields of `select` and `sort`, `by` of
  `group`) words joined by hyphens with no space around them name one field:
  `select headers.content-type` reads the field `content-type`, and the printed
  program keeps the name as written; `a - b` with spaces stays a subtraction.
- A listing of entries sorted by another field across several directories
  (`find … |> sort size`) is printed as a table, not as a tree that would group
  the rows by directory and lose their order.
- The report carries `ran` whenever another program ran in place of the
  written text: the reading of a sentence and an accepted candidate as well as
  a correction.
- A form error offers at most three candidates, the closest to the written
  word first and those that remove or overwrite last.
- An `each` whose iterations run programs returns the record of every
  program, not only of the last one; the text of the result names a loop that
  ran in order although it asked for `parallel: N`, with the reason.
- `write`, `replace`, `insert`, `edit` and `patch` with `validate: warn` report
  the added syntax errors as the notable effect `syntax_errors_added`.
- `find` and `list` fill `encoding`, `line_ending`, `bom`, `mime` and `binary`
  when a later stage names them.
- The text of `git.resolve action: list` shows the start of both sides of each
  conflict; the Markdown table of records has the columns of the text form.
- `code.rename` reports the diff of every file it changed.
- Shorter results for agents. With `language: pl` the English message of an
  error (`message_en`) is shown only with `verbosity: detailed`; the JSON form
  keeps it. The conclusions of a failed call that join it with the facts of the
  session, and their `next` programs, are given only with `verbosity:
  detailed`. The line `defaulted …` of a change is shown only with
  `verbosity: detailed`. `E_NOT_FOUND` of a missing path lists at most three
  names of the nearest directory that resemble the written one, without the
  directory, and no unrelated names. A problem that the translated message
  already states is not repeated in the line `problem`.
- With `base` (call parameter or `session base:`) the paths of an error in the
  text form (message, `location`, `found`, `expected`, `sample` and the
  details) are written relative to `base`, like the records, the changes and
  the diff; the programs of `fix`, `next` and the candidates stay as they are.
- The text form of `info` shows the path, type, size and time of change and
  the fields the call asked for (`hash`, `details`); `exists` appears when a
  path does not exist. The other fields come with `verbosity: detailed` or
  `fields`.
- `nurt serve` and `nurt mcp` do not hold a call longer than 3.5 s: a call
  that has not ended by then answers with the status `running` and the
  identifier of the call (`c1`) and goes on in the background, also when it
  holds a pipe, a redirection, `steps` or `verify`; a preview and a cancelled
  call are waited for. A program of `run` that continued as a job is followed
  as well. The result of the call or job comes once with the next answer of
  the session, in the new member `background` of the report and, in the text
  forms, as `finished in the background: c1 · 41.2s · <program>` before the
  result of that answer; the agent no longer has to poll `jobs`. Only an
  answer given to the client carries these results, so the result of a call
  that itself went on in the background never holds another one. The results
  are kept in the memory of the server and end with it. A client of
  `nurt serve` (the libraries of the languages) that runs a program longer
  than 3.5 s receives `running` and the result with its next call.
- A `match` record of `search` that stands for a line with several matches
  carries the further ones in the new field `others`, and `replace` after
  `search` replaces every match of the line; before, only the first match of a
  line was replaced (`blob/v0.1.9/` twice in one line).
- `session defaults: {verbosity: "quiet", diff: "stat", format: "compact"}`
  keeps the form of the results for the later calls of the session that do not
  give these call parameters.
- **Breaking:** a loop that ends by a condition that reads `exit_code`
  (`repeat until: exit_code == 1`, or a `while exit_code == 0` whose condition
  stops holding) accepts the exit code of the last program when it is not 0:
  the program is a row of the records, the report has no `exec`, the verdict is
  `OK` and the process `nurt` ends with 0. A loop that ends with a program that
  exited with 0 keeps the program in `exec`.
- `git.resolve` counts the resolved hunks of a file as `replacements`, not as
  added lines.
- The preview and the result of `create type: directory`, of `write` into a new
  directory and of the steps of a conflict mark the directories they create
  (`flags: ["directory"]`), so the first line counts them as directories.
- `firewall.remove` with `backend: nftables` deletes the table (`inet nurt`)
  when the removal leaves it with no rule and only accepting filter chains, as
  `firewall.allow` created it; the undo of the first rule leaves the ruleset as
  it was. The ruleset is listed again after the rules are deleted, and the
  table is deleted only when that listing still shows it empty.
- `firewall.allow`, `firewall.deny`, `firewall.remove` and their undo hold one
  exclusive lock of the host while they change the rules (the file
  `nurt-firewall.lock` in `/run` or `/var/run`, where only the administrator
  writes; on Windows the mutex `NurtFirewall\Changes` in a private namespace
  whose boundary carries the SID of the administrators, so only a process of
  an administrator or of `SYSTEM` makes or opens it, since any account may
  write to `%ProgramData%` and may make a mutex in `Global\` and could hold
  such a lock for ever), so the changes of two sessions
  do not interleave. A change waits up to 60 seconds for a lock that another
  change holds and then ends with `E_IN_USE`; a lock that cannot be opened
  (a missing directory) ends with `E_IO`. An account that may not make the
  lock, and a system without those directories, run the change without the
  lock, and the report carries the new note `lock_skipped` (warning) with the
  place of the lock and the reason.
- An `undo` by inverse programs that cannot mark its entry `undone` in the
  log, and an entry with nothing to restore that cannot be expired as
  irreversible, give the new note `log_state_not_recorded` (warning) with the
  entry and the error, instead of dropping the failure. The state of an entry
  undone by inverse programs is read again under the locks of its parts
  before it is written, so a concurrent expiry or undo is not overwritten.
- `accounts.create` records the state of the account as the system holds it
  after the creation (identifier, shell, home directory, lock) and whether the
  creation made the home directory; `undo` of the creation removes that home
  directory through the trash, and keeps one that stood before the account.
  On Linux the default home directory is read from `useradd -D` (`HOME=`).
- `run` passes its watched directories to the program in the variable
  `NURT_RUN_WATCH` when it detects changes and kept the previous content of
  every watched file (automatic detection not skipped, `run.preimage` not
  `off`, no limit of the previous content reached), together with
  `NURT_RUN_MARKER`, the path of a marker file in the state directory that the
  run holds under an exclusive lock of the operating system until it ends. npm
  of Nurt that finds its project inside these directories while the run holds
  the lock makes no entry of its own and leaves the changes to the entry of
  the run; npm started later by a process that outlived the run, or after a
  crash of the run, finds the marker gone or unlocked and makes its own entry.
  A marker that no run holds is removed by npm and by the next run. Only a
  value of the shape that `run` gives (an absolute path
  `…/run-markers/<pid>-<n>.run` naming a regular file, not a link) is taken
  for a marker, so a variable `NURT_RUN_MARKER` set to another file neither
  locks nor removes it. npm that leaves its changes to the run holds a shared
  lock on the file of the users beside the marker (`<pid>-<n>.users`) while
  it works; before its last scan the run takes the exclusive lock of that
  file and so waits for such npm, also npm that the program left running in
  the background, up to 10 minutes. The run keeps that lock until its marker
  file is removed, so npm that starts during or after the last scan finds the
  lock taken or no marker and makes its own entry. When the run stops waiting
  it removes the marker at once, so npm that starts later makes its own entry
  as well, and gives the note `detection_scope`; npm that was still at work
  writes a warning on the standard error, as its changes after the last scan
  of the run are in no entry.
- `run` with change detection marks its entry irreversible once per
  `node_modules` directory in which the program deleted or changed paths: the
  previous content of `node_modules` is not kept (`run.preimage_exclude`), so
  `undo` of `npm uninstall` restores `package.json` and `package-lock.json` and
  the reason names the number of paths and `npm install`. Before, these changes
  had neither a log item nor a reason of irreversibility.
- `at(map, key)` and `map[key]` read the value under a text key of a map or the
  field of a record (`null` when absent), so `headers["content-type"]` reads a
  header whose name has a hyphen in an expression; `headers."content-type"`
  does the same.
- The programs of the administration commands run with `LC_ALL=C` together with
  the variables of the call; before, the variables of the call replaced it.
- A directory restored by `undo` or `redo` has no size of its own in the
  changes of the result: the size that a file system gives a directory
  depends on the host (4096 on ext4, 0 on NTFS), so only the bytes of the files
  below it count.

### Fixed

- An unquoted path with a dot followed by lower-case letters in a segment
  (`mv /tmp/.cache/a.txt /tmp/.cache/old`) is read as the path; the lexer read
  it as a regular expression with fields and divisions and the place answered
  `E_TYPE`. A run of the conformance suite failed now and then on it, because
  its temporary directory `.tmpXXXXXX` is sometimes all lower case.
- A failed conformance case names the error of the report even when the case
  does not expect an error.
- A change that keeps nothing and is irreversible (for example the stop of a
  job or `restart`) expires its entry by reading that entry alone; before, it
  read every entry of the trash of the volume, which all the accounts and
  processes on the volume share. With tens of thousands of entries such a call
  took seconds, and `nurt serve` and `nurt mcp` answered it with `running`.
- The release check runs the conformance suite (`conformance/`) against
  `nurt serve --stdio`, and `tests/run-all.sh` has the step `conformance`; no
  check ran the suite before.
- The workflows install the toolchain with `tools/ci/install-toolchain.sh`,
  which repeats the download after a network failure of the runner.
- `tools/release/bump_version.py` raises a file header that names any release
  older than the new one, and `--check` reports it; before, only the header of
  the previous release was raised, and 462 files kept older versions.
- The link of the section 0.1.8 of this changelog, which was missing; it names
  the release 0.1.9, with which the changes of 0.1.8 were published.
- A change whose previous content the trash would not keep (larger than
  `nurt-trash.max_op_size`, the size budget with `nurt-trash.oversize = skip`,
  a stopped space service, a volume without a trash) stops again with
  `E_APPROVAL_REQUIRED` before it changes anything, as designed; the rule of
  approval had stopped asking when it was limited to the critical commands.
  A preview names the approval as well.
- The volume of the state directory holds the trash also when it lies in
  memory (tmpfs): a change there is undone, and `verify` rolls it back, instead
  of running without undo on hosts whose temporary directory is in memory.
- `move` between two mount points of one file system (a bind mount) moves the
  file by copy and removal instead of failing with `E_IO` (`cross_device`).
- The check of PowerShell accepts a multiplier after an operator
  (`3 + 2GB`); a write of such a script is no longer rolled back.
- `nurt migrate` translates `-Path $d` of a variable as `@d.value`.
- A mistyped command with the call parameter `base` gives `E_AMBIGUOUS` with
  the corrected program instead of a search for the mistyped word.
- `copy` with `on_conflict: overwrite` of identical content reports
  `unchanged` and writes nothing.
- The caption of a shortened output names the lines it shows: `first N`,
  `first H and last T` or `last N`.
- `undo` and `redo` report "restored N entries".
- `doctor` reports the type and the features of the file system of the state
  directory.
- The time limit of `nurt test --timeout` bounds the cleanup after a test.
- The release archive holds the images of `branding/` that `README.md` shows.
- `status` of the service keeps the reason of the last failure of a module
  while the module starts again: the supervisor cleared it at every restart,
  so a module that failed again and again reported no reason exactly then.
  The test `module_panic_isolated_other_keeps_running` failed now and then
  for this reason.
- The time zone of the host reads the variable `TZ` as `git` and the C
  library do: a name of the time zone database (`Europe/Warsaw`,
  `:Europe/Warsaw`), the path of a zone file such as `:/etc/localtime` or
  `/usr/share/zoneinfo/Europe/Warsaw` (read as the zone it points to), or a
  rule of POSIX (`UTC0`, `CET-1CEST,M3.5.0,M10.5.0/3`), which the commits of
  `git.*` and the schedule now obey. A text that is neither is passed over,
  and the zone of the system is read: the link `/etc/localtime`, then
  `/etc/timezone`. A name is taken only when the time zone database that
  Nurt reads knows it, as only then can Nurt count its time: on a host
  without a database (no `tzdata`) `TZ=Europe/Warsaw` is passed over, so the
  report does not name a zone in which `git` would record the offset 0 and
  the schedule `local` would fail; a rule of POSIX needs no database and is
  taken. Before, any value was
  taken unchecked, and `TZ=:/etc/localtime`, a common setting, or a rule of
  POSIX made `git`, the schedule and the clock count time in UTC instead of
  the zone of the host.
- A rollback of a `run` no longer skips a file that the program was allowed
  to write when the content that the log kept of it cannot be read: before,
  the size and the modification time alone decided then, and a file
  rewritten with the same size and time stayed as the program left it. Such
  a file is now restored, or reported as not restored.
- A hyphen joined to the words around it after a path is part of the key in
  an expression, as in a field list: `filter headers.content-type == "x"`
  reads the header `content-type`; before, it subtracted the field `type`, and
  `headers.x-size` silently subtracted the field `size`. A subtraction is
  written with spaces.
- A change or removal by `run` of a path that a `.gitignore` file lists is
  marked irreversible when no copy of its previous content was kept. Only the
  explicit list of caches (`__pycache__`, `.pytest_cache`, `.mypy_cache`,
  `.ruff_cache`, `.tox`, `.hypothesis`) and the names of
  `run.preimage_exclude` stay unannounced; the rules of `.gitignore` files are
  no longer read for this decision. Before, a removed `.env` or `*.db` left no
  trace in the report or the log.
- `ls`, `dir` and `gci` written as a command are corrected into
  `list ... hidden: false`, as `ls` hides the names that start with a dot.
  The table of synonyms takes the key `with` (arguments that a command
  synonym adds); the binder adds them unless the stage gives the parameter,
  and the correction shows the stage with them (`list "/x" hidden: false`).
  Before, `ls "/x" |> count` counted hidden entries too.
- `@changed` and the session context hold only the files of a change that was
  applied. A change that was only planned, was refused with
  `E_APPROVAL_REQUIRED` or was rolled back no longer enters them; before, an
  `erase` refused for want of an approval made its target the last changed
  file.
- A command that changes files and is called without its path is not run on
  the last file of the session: `remove` or `rename to: "b.txt"` without a
  path ends with `E_MISSING_PARAM`, and the next steps give the program with
  the path filled in. The path is still filled in for a command that only
  reads.
- The text of `E_STALE` says that the tag is accepted with or without its
  content hash (the ending `-sha256:<hex>`) instead of the unclear "with or
  without `-sha256:`".
- In Polish the note `deprecated_shell` is translated as a whole: a template
  equal to the detail goes before a template with a place, so `use: run [...]
  or a command of Nurt` is no longer left half in English.
- `join` checks `right_on` against the records of the right side, not of the
  input.
- `ws.connect` to a `wss://` server that answers the TLS handshake slowly no
  longer fails with `EAGAIN`.
- A commit, tag or reflog entry made by `git.worktree`, `git.branch`, `git.tag`,
  `git.clone` and `git.fetch` takes the identity of the configuration file of
  `$XDG_CONFIG_HOME/git` (by default `~/.config/git/config`) and of
  `GIT_CONFIG_GLOBAL`, not only of `~/.gitconfig`, instead of
  `nurt <nurt@localhost>`.
- `schedule.run`, `schedule.create` and the other schedule commands of a
  console program reach the running background service of the account; before,
  the link to the service was missing from the context of the program, so
  `schedule.run` ran the action in the console (`run by the console, without
  the service`) even when `nurt service status` reported the service running.
- `nurt service run` runs the pipelines of the schedules: a run in the service
  failed with `the service has no runner for scheduled pipelines`. The action
  runs as an operation of the session `schedule:<id>` in the base directory of
  the schedule, and `history` and `undo` see its change.
- `git.stage`, `git.restore`, `git.commit` and `git.review` with a relative
  path in `paths` no longer fail with `E_INTERNAL_CORRECTION` (`the literal …
  does not appear in the program`); the check of the corrections keeps a path
  that binding leaves relative to the repository.
- `git.log path:` reads a relative path against the root of the repository,
  as `git log -- <path>` does, and not against the `base` of the session.
- The error `E_LOG_CONFLICT` of an `undo` whose file was changed outside the
  log no longer offers `on_conflict: include_later`, which failed with the same
  conflict; it offers `force` and `restore`. The preview of an `undo` with
  `on_conflict: include_later`, `force` or `abort` gives the outcome of the
  undo itself, and the preview of a refused undo names the choice of
  `on_conflict` as the next step instead of `preview: false`.
- `max_rss` of `run` is the size of the program and not of the process that
  started it: on Linux a program inherits the peak of its parent through
  `fork`, which gave 223 MiB for `/usr/bin/true`; a size that cannot be told
  apart from the inherited one is left out.
- `select` after `run` shows the selected fields in the text form.
- `code.diagnostics` with pyright no longer waits for the time limit and falls
  back to syntax diagnostics: pyright registers pull diagnostics
  (`textDocument/diagnostic`) only after the document is opened and then
  publishes nothing; the wait for a publication now ends at such a
  registration and the server is asked at once. `code.actions` uses the same
  path.
- The expiry review after a commit runs on a thread of its own in the engine,
  one at a time, so a call that commits (`undo`, `redo`, a change) no longer
  waits while the review reads every entry of a large log; the review at the
  start of a program and after a commit spends at most 300 ms on reclaiming
  entries and leaves the rest to the following reviews.
- The notes of a result in Polish (`language: pl`) translate their details,
  also the reasons of an irreversible change, the size of a mass deletion and
  the limits of the trash; before, a Polish sentence was followed by an
  English detail.
- With `base`, a path of an error that only holds the base inside it
  (`/data/app/x` for the base `/app`) stays whole; before, the base was taken
  out of the middle of the path.
- A ready program of `fix` shown in one line writes a text with a line break
  and a quote with escapes; before, a raw literal `r#"…"#` with `\n` in it read
  back with the two characters `\` and `n`.
- The tool description lists `run [...] |> lines |> filter text ~ /x/ |> first
  5` as the form that replaces a pipe of a shell.
- The expected parameters of an unknown one list first a parameter of which
  the written name is a part (`checkpoint_id` for `id`).
- The Polish texts of `E_ROLLED_BACK` and `E_ASSERT` name a failed part of
  `steps` or `atomic` and the rollback in `verify` instead of a verification
  that did not take place.
- The first line of the preview of `code.rename` counts the edits and not the
  summary of the plan.
- The help writes an enumeration without a default in parentheses,
  `action:(list|add|unstage)*`, so that its first value is not read as one.
- `E_TIMEOUT` and the other errors of a stopped run say `the program ran`
  instead of `effect applied`.
- The changes of a run no longer list the files of the state directory of
  Nurt (log, trash, jobs) when the watched directory holds it.
- The note `detection_scope` that a directory is too large to scan is given
  once for a session; the seconds in it made every note new.
- Reading a job that `stop` ended is no longer an `ERROR`.
- The answer to a sentence about the files of a directory says that it counts
  the subdirectories too and that `depth: 1` gives the first level.
- Deleting the `base` directory of the call, or a directory that holds it,
  gives a warning, and the list of changes names it in full instead of `.`.
- The line that ends a part of a long text is in Polish for a response in
  Polish; the calls `more: next` stay as they are.
- A call `timeout` also stops a stage that waits, such as `run` of a program
  that does not end.
- A command of a group written with one path and no named argument
  (`git.stash "/repo"`) is no longer read as a sentence and run as `find`.
- `name:` of `git.checkpoint action: create` is no longer corrected to
  `symbol:`; a parameter of `compare` given to `create` is an error.
- A sentence that names a kind of files (`ile jest plików txt w …`) keeps it as
  the glob of the program.
- The note `detection_scope` that says that the changes of a `run` were not
  detected is shown at the verbosity `normal`.
- The preview of an `each` lists a directory that its iterations create once.
- `diff` of a missing file offers no program that compares the other file with
  itself, and `format: zstd` of `compress` offers `algorithm: zstd` instead of
  removing the argument.
- `search mode: syntax` with a pattern that does not parse for the language of
  a file says so with the note `nothing_matched` instead of finding nothing.
- `undo` and `redo` of an operation that changed many targets take time in
  proportion to their number instead of its square; the undo and redo of an
  extraction of 100 000 files take less than half of the time they took.
- `join` accepts a catalog command given as a field, such as `session.changes`,
  as the pipeline to join.
- A `run` of a program that changes a protected path outside the watch names
  the path with `/` on Windows too.
- On macOS, a server sent to a child process over the IPC channel arrives as
  a listening handle instead of `null`.
- The bash interpreter fills `GROUPS` on macOS, and its `--version` and
  `--help` name the machine type of `MACHTYPE` on every system.
- On Windows, `git` removes the links to directories of a reftable shadow, and
  the trace of the writes of a `run` follows directories given by their short
  names.
- The count of the `delete_tree` note includes the directory itself, so it
  agrees with the files and directories of the summary of `remove` and `erase`.
- `E_PROGRAM_NOT_FOUND` offers a program of the search path only within 1 edit
  of a short name and 2 of a longer one, and the full path for the running
  executable.
- `E_GIT_NOT_REPOSITORY` offers `git.init` of the path instead of
  `run ["git", "init"]`.
- The conclusions of a session no longer name a directory that is only a prefix
  of the path in an error, no longer apply to errors that do not depend on file
  content, and no longer tie a failure to the changes of the session when no
  process ran.
- The report of an effect that a failed `verify` rolled back no longer lists the
  changes, the difference and the operation number of the effect.
- A `when` program whose branch that changes did not run and whose branch that
  reads returned records no longer reports `nothing_matched`.
- `undo` of a change of permissions no longer fails with `E_LOG_CONFLICT`
  because the content of the file was written later; the permissions are
  restored and the content stays. A later change of permissions, a removal or a
  rename is still a conflict.
- The input `if]` that the fuzz target `correct` saved as failing is kept as a
  test and as a seed of the corpus.
- `each` with `parallel: N` whose block only reads returns the records of every
  iteration, in the order of the items, as `each` without `parallel:` does.
- `code.references` with a directory in `path` and no `language:` reads every
  file below the directory whose language is known from its extension, instead
  of failing with `E_UNSUPPORTED_LANGUAGE`.
- `code.edit` with `validate:` and `code.diagnostics` report a syntax error
  where it begins, not at 1:1 after statements that parse.
- `code.symbols` gives the range of the whole declaration, so `end_line` agrees
  with `code.outline`, when the language server gives the range of the name
  only.
- The result of a signed `git.tag` has the note `signed` with the key, as the
  result of `git.commit` has.
- The refusal of a flag joined to a word (`headers.content-type` where a field
  is not taken) no longer offers a fix that cuts the word.
- The error of a sum or an average over text values offers the fix
  `select n: int(n)` only for a plain field name, where the program binds.
- `patch` given a path as the diff refuses with `E_FORMAT` and a fix that uses
  `from:`.
- An absolute path with `..` segments, as `read "/srv/work/../work/one.txt"`, no
  longer ends with `E_INTERNAL_CORRECTION` and exit code 70: the check of the
  corrected program compares the path after the removal of its parent segments.
- `test.show` of a stored failed run is no longer headed as an error.
- Undo of a Windows ACL keeps the flags auto-inherited of the restored
  descriptor; undo of `attributes` restores the Windows attributes.
- Undo of a removed tree keeps the hard links between the files of the tree,
  also when undo recreates the directory and copies its entries into it
  (Windows).
- Undo of a `run` that created a directory, such as `npm install` creating
  `node_modules`, removes the directory with what the program wrote into it
  instead of failing with `E_LOG_CONFLICT` on every file inside. It is still
  refused when a later entry changed something inside the directory.
- On macOS `remove`, `move` and undo of a named pipe (fifo) no longer wait
  forever for a writer: reading a file opens it without blocking and refuses
  special files, as on Linux.
- On macOS undo of a copied tree that holds a loop of symbolic links no longer
  fails with `E_IO`: the volume and the path key of such a link are those of
  its directory.
- On Windows the times set on a symbolic link apply to the link itself, not to
  the file it names; undo and redo of a tree with a link no longer change the
  time of that file.
- A rollback of a construct that ran a program (`repeat`, `while`, `each`,
  `steps` with `run`) restores only the files of the watched directory that the
  program changed. Before, it rewrote every file it had declared as a possible
  external write, up to the budget of preserved content, and ended with
  `E_ROLLBACK_FAILED` for the files above the budget. A file counts as
  unchanged when its kind, size and modification time are those it had and its
  content is the content kept of it, so a rewrite that keeps the time
  (`cp -p`, `touch -r`, `rsync -t`) is still restored.
- The correction of `cat … | wc -l` names the pipe (`|` → `|>`) and no longer
  reports `wc -l → count` twice.
- The counts of the first line of the result of `each … copy` and of `steps`
  count the directories as directories: the kind of an entry changed inside a
  construct is taken from the committed log entry.
- The report of a loop no longer lists a file both as created and as
  `unchanged … identical` when a later iteration wrote the same content.
- The text of `E_STALE` says that the ending `-sha256:<hex>` of a tag is its
  content hash.
- Text in windows-1250 with letters such as `ż` (byte `0xBF`) is no longer
  taken for damaged UTF-8: `read` decodes it instead of failing with
  `E_ENCODING`.
- The counts of `undo` and `redo` count a directory that the entry lists with
  its content once: the content is not counted again as the tree of the
  directory.
- `convert` to an encoding that gives the same bytes (ASCII text to
  windows-1250) reports `unchanged` and records no operation.
- The error of `params` for a JSON text value no longer calls it a bare word:
  the text is bound as a text.
- The candidates of an unknown parameter or field name the parameter or field
  of which the written word is a part first (`checkpoint_id` for `id`,
  `start_type` for `enabled`) and no longer repeat a field already selected.
- `run` no longer takes a device (`/dev/null` in `curl -o /dev/null`) or a path
  of `/proc` or `/sys` for a directory to watch.
- `read … key:` of an XML document gives the keys of the found nodes in the key
  syntax (`cfg.host.@name`), not in the form of the document model
  (`cfg.host.+@name`).
- `trash.space` lists a volume mounted at several places once.
- `remote.run` starts `nurt serve --stdio` on the remote host; before, the
  remote Nurt refused to serve and the call ended with `E_EXTERNAL_FAILED`. A
  failed start names the first line of the error of the remote program, gives
  the detail `started: false` and is no longer marked as an irreversible
  external effect; the message is one line and names its code once.
- `history` lists an operation outside the file system that `undo` reversed
  with its inverse programs (`unmount`, `stop`, `disable`, `sysctl.set`) as
  `undone`, and an irreversible operation that left nothing to restore
  (`restart`, `disks.format`) as `expired`; `undo` without a number passes both
  by. The states are given before the filter `state` and the later stages, so
  `history state: undone` and `filter state == "undone"` list such an
  operation and `state: available` does not. The log records both states in the
  entry itself (`LogStore::mark_undone`, `LogStore::mark_expired`), so the
  filter, the limit and the choice of `undo` without a number read them without
  a scan of the file of the inverse operations; that file answers only for
  entries written before this version. `undo` without a number reads the log
  page by page until it finds an entry to undo, and an entry that inverse
  programs wrote is undone by its number; when only such entries are left,
  `undo` says so (`E_LOG_NOOP`, `next_step: undo <N>`).
- `host` reads the time zone of the system (`/etc/localtime` on Linux and
  macOS, the zone of Windows) when `TZ` is not set; before, it gave `UTC`.
- A comma between the arguments of a stage in a nested pipeline
  (`websocket: (select a, b)`) is removed as at the top level, instead of
  ending with `E_SYNTAX`.
- A command line option written after the program (`nurt 'evaluate 1'
  --format=json`) is named in the message: it is an option of the command line
  and stands before the program.
- The message of an administration program that fails with several lines of
  output (`mount`) joins the lines, with the lines in the detail `output`,
  instead of showing `\n`.
- The background calls `c1`, `c2` of a session are told apart from jobs:
  `jobs "c2"` says that the call continues in the background and that its
  result comes with the next answer of the session; the result of a background
  call without a command shows its program.

### Security

- The website build takes `css-what` 8.1.0 through an override (Dependabot
  alerts 16–18).

### Added

- PowerShell: `Invoke-Command`, `New-PSSession` and `Enter-PSSession` with
  `-ComputerName` (item 17.2) use the PowerShell remoting protocol over WS-Management, as
  PowerShell does, instead of SSH: HTTPS (port 5986 unless `-Port` says another);
  with `-Credential` the account is proved with NTLM, or with a user name and
  password for `-Authentication Basic`, and without `-Credential` (or with
  `-Authentication Kerberos`) the Kerberos ticket of the user is used, through the
  program `curl` of the system, which reads the ticket (`kinit` on Linux and
  macOS, the logon on Windows). `-HostName` and `-SSHTransport` keep SSH. A
  session keeps its transport, the output of a script comes back as the text of
  its objects, each command and each line of `Enter-PSSession` runs in a runspace
  pool of its own, and plain HTTP (port 5985) and CredSSP stay
  `E_PSRP_UNSUPPORTED`. A `workflow` and a `configuration` run (see the entries
  above) instead of being rejected.
- On Linux, `run` learns the process that wrote each file of the watched
  directories (fanotify; it needs `CAP_SYS_ADMIN`), on Windows (administrator
  rights) it does so with an event trace of the file and process providers, and on
  macOS (root) with `fs_usage`; a change that only processes outside the process
  tree of the program wrote, such as a build started elsewhere, is left out. A
  write by a process that cannot be recognised stays attributed to the program.
  Without the right nothing changes: the changes are found by the comparison, and
  the note `detection_scope` says that the changes of other processes are not told
  apart.
- Node.js: the missing parts of the TLS, IPC and performance layers are in:
  handles sent over the IPC channel of a child process (`child.send(message,
  handle)`), the `ALPNCallback` of a TLS server, `SecureContext.loadPKCS12`, the
  event `keylog`, the exported keying material, `samplePerIteration` of the
  event loop delay histogram, and the `halfLife` and the export of histograms.
  The entries below describe each of them.
- Node.js: the `ALPNCallback` option of `tls.createServer` works: the server
  calls it with the `servername` and the protocols that the client offered and
  accepts the protocol that it returns; `undefined` rejects the handshake with
  the alert `no_application_protocol`, and a protocol that is not offered throws
  `ERR_TLS_ALPN_CALLBACK_INVALID_RESULT` in the socket. The callback is not
  called for a client that offers no protocol.
- Node.js: `child.send(message, handle)` and `process.send(message, handle)` pass
  a TCP socket, a TCP server or a pipe socket over the IPC channel on Unix: the
  descriptor travels with the message (`SCM_RIGHTS`) and the receiving process
  gets a new handle in `pendingHandle` before `onread`, so `net.Socket` and
  `net.Server` objects arrive in the child as in Node.js. A handle that has no
  descriptor (UDP sockets) still throws `ERR_METHOD_NOT_IMPLEMENTED`, and on
  Windows a write with a handle fails.
- PowerShell: desired state configuration (item 17.2). A `configuration` is defined as a
  function with the extra parameters `-OutputPath` and `-ConfigurationData`;
  calling it runs the keywords `Node`, `Import-DscResource` and the resources
  `File`, `Script`, `Log` and `Environment`, and writes one MOF document per
  node (`<node>.mof`) into `-OutputPath`; `$AllNodes` and `$Node` come from
  `-ConfigurationData`. `Start-DscConfiguration -Path` applies the documents
  of this computer in the order of `DependsOn` (a resource whose test fails is
  set), `Test-DscConfiguration` and `Get-DscConfiguration` read the applied
  configuration or a path, `Get-DscResource` lists the resources and
  `Invoke-DscResource` calls `Get`, `Set` or `Test` of one resource.
- Node.js: histograms keep the exponentially weighted statistics of a
  `halfLife` (in milliseconds) and a `threshold`: `ewmaMean`, `ewmaStddev`,
  `ewmaErrorRate` and `burnRate` work instead of throwing
  `ERR_METHOD_NOT_IMPLEMENTED`. `histogram.export()` returns the state as a
  CBOR map in a `Uint8Array`, and `perf_hooks.importHistogram(data)` rebuilds a
  histogram from it, or throws `ERR_INVALID_ARG_VALUE` for data that is not such
  a map.
- Node.js: `SecureContext.loadPKCS12(bundle, passphrase)` reads a PKCS#12
  bundle (PBES1 and PBES2 bags, MAC check) and sets the key, the chain and the
  trusted certificates of the context; a wrong passphrase throws
  `ERR_OSSL_PKCS12_MAC_VERIFY_FAILURE` and unreadable data
  `ERR_OSSL_UNSUPPORTED`. The crate `p12-keystore` 0.4.2 (MIT or Apache-2.0) is
  the new dependency.
- PowerShell: a `workflow` is parsed and runs (item 17.2). `parallel { }` runs each of
  its statements on a thread of its own, `sequence { }` runs them in order,
  `InlineScript { }` runs its statements in a scope of their own and
  `foreach -Parallel` (with `-ThrottleLimit`, 5 threads by default) runs the
  body once per item. The output of the branches comes in the order of the
  branches, and a variable that a branch assigns at the top level of its
  block is visible after the statement.
- Node.js: the permission model of `--permission` with `--allow-fs-read`,
  `--allow-fs-write`, `--allow-child-process`, `--allow-worker`, `--allow-addons`
  and `--allow-wasi`; a call of the files, the child processes, the workers, the
  addons or WASI that the options do not allow throws `ERR_ACCESS_DENIED` with
  the `permission` and the `resource`, and `process.permission.has()` and
  `process.permission.drop()` follow the options.
- Node.js: the event `keylog` of a TLS socket gives every secret of the
  handshake as one line of the NSS key log format (`CLIENT_RANDOM`,
  `CLIENT_HANDSHAKE_TRAFFIC_SECRET` and the other labels of rustls, followed by
  the client random and the secret in hexadecimal), as Node does for
  `tls.connect` and `tls.Server`.
- Node.js: `tlsSocket.getEphemeralKeyInfo()` on a client socket returns the
  `type`, the `name` and the `size` of the key exchange of the handshake, `null`
  on a server socket and an empty object for a hybrid group; `renegotiate()`
  fails with `ERR_SSL_NO_RENEGOTIATION`, as OpenSSL does when it does not
  renegotiate, instead of `ERR_METHOD_NOT_IMPLEMENTED`.
- PowerShell: `Add-Member` accepts every member type (item 17.2), including `MemberSet`
  (items given as description objects or hashtables with `Name`,
  `MemberType`, `Value`, `SecondValue`), `CodeProperty` and `CodeMethod`
  (static `Type::Method` references that receive the object) and
  `ParameterizedProperty`.
- Git: a repository with `extensions.refStorage = reftable` (names of 20
  bytes) is read and written like one with files, without a new crate: the
  tables of `reftable/` with their references and deflated logs, the stack
  `tables.list` with its lock file, new tables for the changes and the merging
  of tables of a similar size. A linked working tree of such a repository is
  refused with `E_GIT_UNSUPPORTED`; a storage other than `files` and `reftable`
  still is.
- Bytes literal `b"..."`: printable ASCII and the escapes `\\`, `\"`, `\n`, `\r`,
  `\t`, `\0` and `\xNN`. `write "/a/h.bin" data: b"MZ\x90\x00"` writes bytes; a
  text given for `data` fails with `E_TYPE` and a `fix` that writes the same
  text as `b"..."`. A character outside ASCII in the literal is `E_SYNTAX` with
  a `fix` that writes its UTF-8 bytes as `\xNN`.
- `project.check commands:` accepts a name that is none of the steps `format`,
  `build`, `lint` and `test`: it defines a step of the call that runs after the
  steps of the table, in the order of the call. A chain of any programs is one
  check that stops at the first failed step, reports its first diagnostics and
  the steps that did not run, and continues as one background job; `rerun` of a
  failed step of the call is `project.check commands: {name: [...]}`.
- The `effect` record has the field `path`, the path of the target of an effect
  that changed exactly one file: `write "/a/b.txt" "x" |> select path` works.
- Node.js: `monitorEventLoopDelay({ samplePerIteration: true })` records one
  sample per loop iteration instead of throwing `ERR_METHOD_NOT_IMPLEMENTED`,
  and `tlsSocket.exportKeyingMaterial(length, label, context)` returns the
  keying material of the session (RFC 5705).
- PowerShell: `Add-Member -MemberType PropertySet -Name N -Value @('A', 'B')`
  adds a `PropertySet` member that names the listed properties; `Get-Member
  -MemberType PropertySet` lists it.
- An unknown value, parameter or field and an invalid value (`E_UNKNOWN_VALUE`,
  `E_UNKNOWN_PARAM`, `E_UNKNOWN_FIELD`, `E_INVALID_VALUE`) offer the programs
  that write one value of `expected` in place of `found` and compile: one
  program is the `fix`, several are `candidates` that `accept` runs. The code
  of the error is unchanged.
- `by: directory` of `group` and `summarize` is the directory
  of the `path` of a record, also for records that have no field `directory`,
  such as the matches of `search`: `search /^/ DIR glob: "**/*.rs" |>
  summarize by: directory` counts the lines of a tree per directory.
- More refusals carry the program to send again in `fix`: `edit` with the keys
  `old` and `new` (the keys `replace` and `with`, also nested), `run` with a
  command line written as one text (the list of words, or `shell: sh` for the
  syntax of a shell), a `(` not closed before `|>` or before the `as` of
  `each` (the program with `)`), and `recipe save` of a program without a
  base (`scope: account`). The accepted values of a missing parameter list
  every value, the value of the fix first.
- The parameter `name` is corrected to `symbol`, `type` to `cell_type`, and
  the values `up` and `down` to `asc` and `desc`.
- The library `libnurt` can be built in smaller variants: `nurt-core` has the
  features `language`, `code`, `directory`, `documents`, `extensions`, `git`,
  `log`, `network`, `remote`, `schedule` and `verify` (all in the default
  feature `full`), and `nurt-ffi` forwards them, so that
  `cargo build -p nurt-ffi --no-default-features --features language,git`
  builds a library without the other command groups. The executable and the
  default library are unchanged.
- The facts of a session: `@last` (the records of the last call that returned
  records), `@changed` (the files the session changed) and `@failed` (the calls
  that ended with an error) are known to every program without a `let`, and the
  command `context` summarizes them in one record. They are kept in the state
  directory (`<state>/context`), so they survive between calls and processes.
- The first line of the result of `diff` ends with a conclusion in one sentence
  (`3 hunks in 2 files: +12 −3 lines`), and so does the result of `summarize`
  with `fields` and without `by` (`size: 12 values, 3.2mib in total, …`).
- A sentence in Polish or in English that is not a program (`pokaż 10
  największych plików w crates`, `how many python files in src`) runs as the
  program that the rules of intents give, with no language model; `ran` names
  the program. A sentence with several meanings is an error whose `candidates`
  are the programs, and `accept` runs the chosen one.
- A call of one stage that omits only `path` runs with the file that the
  session changed last, and the text of the result starts with the line
  `ran: info path: "/src/a.rs"`. The same line names the program that a
  sentence gave when no correction applied.
- The error of a failed call carries conclusions from the facts of its session:
  the detail `conclusions` holds the sentences (the same error as an earlier
  call, a file of the error that the session changed, a change that precedes the
  failure of a run, a test or a build) and `next_steps` the programs to send.
  A file that the errors of a known tool name in `exec.diagnostics.first[].file`
  (a failed test or a failed build, also as a path relative to the project)
  counts as a file of the error, so `test X failed` is tied to the file that the
  session changed.
- A run, a test run or a check that took at least 50% longer than the earlier
  one of the same kind in the session (and at least 2 s) gets the entry
  `session_conclusion` of `notable`: the sentence, and after `; next: ` the
  program of the next step. The facts of a session keep the durations of the
  last 20 runs (`timings`).
- The text of the result of a sentence in natural language starts with a short
  answer in the language of the sentence, at most 300 characters (`Liczba
  wyników: 10; pierwszy: /src/main.rs (41.2 KiB).`).
- The call parameter `answer` (bool; in the request, the schema, the tool
  definitions and the bindings for Go, Python, Java and .NET) decides whether
  the text of the result opens with that answer: `answer: true` gives it to an
  ordinary program too, in the language of `language`, and `answer: false` takes
  it from a sentence. Without it a sentence is answered and no other program.
- The command line has the option `--answer` (no value) for `exec`, `script`,
  `run` and the shortcut `nurt <program>`; it sets the call parameter `answer`
  to `true`, in the usage, the table of subcommands and the manual.
- `nurt migrate` translates batch files (item 17.1): the extensions `.bat` and
  `.cmd` and `--language cmd` select the language `cmd`. The file is divided with the
  reader and the parser of `nurt-cmd`, the existing batch-file parser; no second
  parser and no tree-sitter grammar are added. The rules `C01` to `C12` translate
  `echo` (also to a file), the state and console commands, `mkdir`, `rmdir`,
  `copy`, `move`, `del`, `ren`, `type` and `dir`, with `&&` and `&`; a wildcard
  becomes a `find` with `glob:`. A change of directory proposes the invocation
  parameter `base`. Labels, `goto`, `if`, `for`, blocks, `||`, `|`, variables and
  every command without a rule are reported with the reason. The measure of the
  replacement of shell commands (`nurt-bench`) translates the commands of `cmd`
  instead of rejecting them. New names: the language `cmd` and the rule
  identifiers `C01` and up. The translation is described in `docs/cli/nurt.md`
  (`nurt migrate`) and `docs/conventions/shell-replacement-measures.md`.
- `run` summarises the output of `cargo` (build, `test`, `clippy`, `nextest`),
  `pytest`, `go`, `npm` (with `jest`, `vitest`, `mocha` and `node --test`),
  `tsc`, `eslint`, `ruff`, `mypy`, `make`, `gcc`, `clang` and `git`: the
  field `diagnostics` of the record has the new fields `passed` and `skipped`
  next to `errors`, `failed` and `warnings`, and each failed test has the file,
  line and message of its failure. `show: summary` of a failed run of a
  program that no tool explains returns its first error lines and then its
  last 5 lines.

### Fixed

- The README named 0.1.10 as the last release without the language front end
  in `libnurt`; it is 0.1.9.
- The tests of the steps `unused-dependencies` and `duplicate-dependencies` of
  `tests/run-all.sh` read the limits from the script; the test of the unused
      dependencies still expected the limit 11 after the limit fell to 0.
  - Small inconsistencies of results: `network.ping` gives the round trips
  rounded to 0.1 ms and documents their unit; `git.rebase action: abort`
  returns the state `aborted` instead of `completed` (`rebased <commit>`);
  `git.stash action: pop` reports a file that it creates as `create`, not
  `modify`; `git.log` leaves out `message` when it only repeats `subject`;
  `hash` returns records with `path` and `hash` only; `jobs` leaves out the
  field `label` of a job without one instead of `null`; `notebook.insert` gives
  an identifier to the existing cells without one in a notebook that uses
  identifiers.
- `by: directory` of `group` and `summarize` binds for records that have a
  `path` (`search /^/ DIR glob: "**/*.rs" |> summarize by: directory`); the
  binder refused it with `E_UNKNOWN_FIELD` before the stage could run.
- The fix of `E_PROGRAM_NOT_FOUND` keeps the absolute path of an existing
  program with a space in one argument (`"/opt/My App/bin/app"`) and offers a
  list of words only to a command whose first positional parameter takes a list.
- A syntax error offers the programs that write one token of its `expected`
  before `found` and compile (`[1, 2 3]` offers `[1, 2 ,3]`), and a type error
  of an integer or a boolean in a place of text offers the program that writes
  it as a text (`write "/a.txt" 42` offers `write "/a.txt" "42"`).

### Changed

- Every build and every test of a release runs on GitHub Actions; the server of
  the project builds and tests nothing. The new workflow `release-check.yml`
  starts when the pull request `release-X.Y.Z` -> `main` is opened, calls `ci.yml`
  and the five binding workflows (which take `workflow_call`), runs the steps of
  `tests/run-all.sh` that they do not run and a gitleaks scan, and posts the commit
  status `nurt/release-check`, which replaces `danaco/git-test`. The workflow
  `release.yml` builds the six Linux and Windows targets with
  `build-release.sh`, the two macOS targets and the setup wizards, signs them with
  Authenticode and `checksums.txt` with the release key from the secrets of the
  environment `release`, and uploads a draft GitHub Release; the new workflow
  `release-prepare.yml` raises the version and regenerates the patterns.
  `tools/release/release.sh` only starts these workflows, waits for them, signs
  the tag and merges; `tools/release/full-check.sh` follows the release check on
      GitHub, and `--local` keeps the earlier check on the machine that calls it.
  - `code.rename` written with a path first (`code.rename "/src" "newName"`) is
  refused with `E_ARITY` as before, and the error now holds in `fix` the
  program with the new name first and the named `path:`, the order of `rename`.
- `write` over the text of an existing file and `convert` show the difference
  of the text in the `change` record (`diff`, `added`, `removed`) as `edit`
  does; the three commands share one function for it.
- The messages of `run` about a missing or unusable working directory name it
  as the working directory of the program (`cwd`) and say that the console has
  no current directory; the codes are unchanged.
- `if_match` accepts the first digits of the content hash, at least 8, with or
  without `sha256:`, as the reports show the hash (`4fdbc441`), and no longer
  refuses them with `E_INVALID_VALUE`.
- `expected` of `E_UNKNOWN_PARAM` and `E_UNKNOWN_FIELD` lists every parameter
  of the form or every field of the records, the nearest first, and no longer
  only the eight nearest names; the list is the one of `usage` and of the
  message.
- The library `nurt-archive` has no error `Unsupported` ("archives are not
  supported by this build"): every format of `archive.list`, `archive.extract`
  and `archive.create` is built into every build, so no build could raise it.
  An archive of another format is still refused with `E_FORMAT`.
- An approval (`approve: true`, `E_APPROVAL_REQUIRED`) is needed only for five
  critical commands (`git.push` with `force`, `force_with_lease`, `delete` or a
  refspec `+src`/`:dst`, `disks.format`, `disks.partition`, `directory.remove`,
  `power.shutdown`) and for elevated rights (`privilege: elevated`, `as_user`,
  the elevated run of `privilege: auto`). A change outside the project, a plain
  `git.push`, `trash.purge`, a `run` with an external or irreversible effect and
  `http.request` or `http.download` to a local address run without an approval;
  the report marks what cannot be undone.
- The zone `free`, the key `scope.free_dirs` and the detail `outside` of
  `E_APPROVAL_REQUIRED` are removed; `scope.free_dirs` in a configuration file
  gives the note of an unknown key.
- The configuration sections `[journal]` are now `[nurt-trash]` and
  `[nurt-log]`; a key of the former section is refused with the name of the new
  key. The public Rust module `nurt_contracts::journal` is `log`, and the types
  `Journal*` are `Log*` or `Trash*`. This change is not backward compatible.
- The thresholds `scope.approve_targets` and `scope.approve_bytes` no longer
  stop a change: the change is applied and the report gets the entry
  `target_count_high` with the sum and the threshold.
- `erase` removes in one call; `confirm`, when given, is checked against the
  token of the targets and a stale token removes nothing (`E_CONFIRM`).
- `copy` and `move` no longer replace an existing target by default: the
  default of `on_conflict` is `error`, as in `rename`; `on_conflict:
  overwrite` keeps the old behaviour and `undo` restores the replaced file.
- `rename` of a directory with `pattern` and `with` no longer walks hidden
  entries and the directories of version control (`.git`, `.hg`, `.svn`)
  unless `hidden: true` is given; the default of `hidden` of `rename` is
  `false`.
- The setting `mcp.notify_jobs` is `true` by default: the MCP server sends
  `job.started` and `job.finished` of a job that outlives its call without a
  setting. `mcp.notify_jobs = false` turns the notifications off.
- The notifications `job.started` and `job.finished` of the MCP server have a
  `data` that is an object of one shape (`text`, `job`, `state`, `program`,
  `label`, `started`); `job.finished` carries the result of the job: the
  elapsed time, the exit code, the signal, the last lines of the standard
  output and of the standard error (`stdout_tail`, `stderr_tail`), the number
  of the detected changes, the number of the operation that `undo` takes (`op`)
  and the output file. The `data` of `job.started` was one line of text. The event
  `job.finished` of `nurt serve` has the optional fields `stdout_tail`,
  `stderr_tail` and `op`.
- The variables `NURT_JOURNAL_MAX_OPS` and `NURT_JOURNAL_*` of the limits are
  `NURT_LOG_MAX_OPS` and `NURT_TRASH_*` (`NURT_TRASH_MAX_AGE`,
  `NURT_TRASH_MAX_SIZE`, `NURT_TRASH_MAX_OP_SIZE`, `NURT_TRASH_OVERSIZE`,
  `NURT_TRASH_OVERWRITE`, `NURT_TRASH_NETWORK`, `NURT_TRASH_REMOVABLE`), and
  `NURT_JOURNAL` is `NURT_TRASH`. A former name is refused with the error of
  the configuration that names the new one, as a key of the former section is.
- In the replacement template of a regular expression without groups, a `$`
  that starts no reference (`${HOME}`, `$PATH`) is a literal `$`; a group
  number above zero stays an error.
- The setup wizard for Windows calls the file of its changes the setup log in
  its windows, messages and documentation; the stage that writes it is
  `setup-log`, and an unreadable file ends Undo with the error
  `setup-log-unreadable` (formerly `journal-unreadable`).
- The lint `clippy::undocumented_unsafe_blocks` is `deny` for the whole workspace
  (`[workspace.lints.clippy]`): every `unsafe` block needs a `SAFETY` comment
  above it or above its statement. Eight crates denied it in their own source
  file before; those attributes are removed.
- `Cargo.lock` holds two packages less (997): `jaq-json` uses `foldhash` 0.2 like
  `serde_json`, and `sysinfo` is built with the features `disk` and `system`,
  the only ones that the code uses. `tools/release/duplicate-packages.md` lists
  the 63 packages that remain in several versions and who keeps them.
- The release builds `libnurt` with the profile `library` of `Cargo.toml`
  (`opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `strip = "symbols"`)
  and the executable with the profile `release`, so the library is smaller; the
  panic boundary of the library still relies on unwinding.
- The stage `join` combines two streams of records by a key: `find DIR |>
  join (session.changes) on: path into: "change" kind: left` returns each
  file with the list of its matching records of the right side, a pipeline
  without effect or a named result. `right_on` names the key of the right
  side, `kind: left` keeps records without a match, and a `null` key matches
  nothing. `join` is allowed after the effect stage, like `group`.

### Changed

- Errors of a known tool that differ only in numbers, paths and addresses are
  one error in the `diagnostics` of `run`: the first is listed with the
  `count` of all, and the new field `distinct_errors` gives the number of
  distinct causes when it is larger than the number listed. The verdict reads
  `cargo: 40 errors (12 distinct), 40 warnings` and `… 30 more errors (2 more
  distinct)`. The header of `test.run` carries `causes` and `causes_more` when
  more tests failed than `failures` shows in detail: each cause with its count
  and the first test that has it.
- `test.run affected: true` runs only the tests of the Cargo packages that the
  files changed in the repository affect, and of the packages that depend on
  them; `affected_since` names the revision the changes are counted from. All
  the tests run when the choice is not certain, for example for a changed file
  outside every package, and the field `selection` of the header tells which
  packages ran or why all of them did.
- `read since: last` returns the difference against the version of the file
  that `read` gave to the session of the call last, or `unchanged: true` when
  the file did not change, so the caller does not carry etags. A call without a
  session, and a version that left the cache, give the text with
  `since_missing: true`.
- `test.run cache: true` returns a stored run that passed for the same code
  (`fingerprint`), directory, command, targets and filter instead of running
  the tests again, with the field `reused_from` that names that run. Failed
  runs, runs with coverage, reruns and truncated fingerprints are never reused.
- `test.run repetitions: n` runs the same command `n` times (1 to 100) and
  stores one run: the header carries `repetitions`, `unstable` (the tests that
  passed in some runs and did not in others, with the numbers of runs) and
  `flaky`. `timeout` limits each run and `wait` the whole call; a run that is
  still going when `wait` ends continues as a job that runs the rest.
- `diff` has the parameters `stat` and `ignore_moved` of `git.diff`: with
  `stat: true` it returns one `change` record with the numbers of added and
  removed lines for each file, and with `ignore_moved: true` it leaves out the
  hunks that only move blocks of lines within a file.
- `libnurt` carries the language front end of the executable, so the calls that
  need a program (`parse`, `check`, running a program) work in the library;
  up to 0.1.9 they failed there with `E_UNSUPPORTED` when the library was
  built for production.
- The first line of a text result that holds all the changes of `git.diff` or
  all the groups of `group` and `summarize` ends with a conclusion in one
  sentence: `3 files changed: 1 new, 2 modified, +35 −3 lines`, `3 groups
  hold 12 records; the largest is src (7)`. A result cut by `limit` and the
  statistics of `fields` have none.
- `run` recognises the output of `tsc` (`file(line,col): error TS2322: message`,
  `Found N errors`) and of `go` (the errors of the compiler and of `go vet`,
  `--- FAIL: TestName` of the tests), as it did of `cargo` and `pytest`. With
  `show: summary` the field `diagnostics` is also returned for a failed run of
  any length, because the last 5 lines that `summary` shows do not hold the
  errors.
- The feature `journal` is `log`: in the member `features` of the answer to
  `initialize` of `nurt serve` and in the record of `host`. A client that
  looks for `journal` no longer finds it. The conformance collection
  `journal/` is `log/`, the case kind `journal` is `log` and the class
  `optional:journal` is `optional:log`.
- The variables `NURT_CMD_JOURNAL` and `NURT_NPM_JOURNAL` are
  `NURT_CMD_TRASH` and `NURT_NPM_TRASH`; the value `off` turns the trash of
  the cmd interpreter and of the npm commands off. The former names have no
  effect.
- The Windows setup records an installation in `setup-log.jsonl` of the
  format `nurt-setup-log/1` (formerly `setup-journal.jsonl`,
  `nurt-setup-journal/1`). An installation made before 0.1.10 cannot be
  undone or repaired by the setup of 0.1.10.
- The problems of the errors no longer say journal: `journal` (a protected
  path of the trash) is `trash`, `journal_unavailable` is `log_unavailable`,
  and `journal_start_timeout`, `journal_format`, `journal_version`,
  `journal_dir` and `journal_owner` are `trash_start_timeout`,
  `trash_format`, `trash_version`, `trash_dir` and `trash_owner`; the detail
  `journal` of a failed preservation is `trash`, and the operation of
  `nurt trash salvage` is recorded as `trash.salvage`.
- `remove` of a directory that a build recreates (`node_modules`, a directory
  with a `CACHEDIR.TAG` file such as the build directory of `cargo`, `target`
  next to `Cargo.toml` or `pom.xml`) deletes it at once, without a copy in the
  trash, so the space is freed. The result lists it under `irreversible`
  (`previous_content_not_kept`) with the detail that the build recreates it,
  and the plan does not count it in the size that the trash would take.

### Fixed

- The first line of the text of an error no longer carries `stage N` (the
  number of the step of the execution, such as `stage 5` or `stage 5a`, which
  does not point at a place of the program); it gives the position `at LINE:COLUMN`
  when the error has one. The field `at.stage` of the JSON report is unchanged.
- `set` and `remove` of a key give the difference of the document like `edit`
  (`diff`, `added`, `removed`) and the hash of the file after the change, so
  the text of the report shows the hash as `before → after` and the lines that
  changed.
- `code.diagnostics` under `source: auto` with a language server that failed or
  did not answer within `code.timeout` writes the note `semantic_fallback` as a
  warning that says the result holds syntax diagnostics only; a missing server
  stays a notice.
- `TLSWrap.exportKeyingMaterial(length, label, context)` of the Node.js
  host checks `length` as Node.js does: a value that is not a number throws
  `ERR_INVALID_ARG_TYPE`, and a number that is not an integer or lies outside
  1 to 65535 throws `ERR_OUT_OF_RANGE` before any memory is reserved. Before
  the change, a huge or negative length was converted without a check.
- A script (`script: true`) whose last pipeline starts a program in the
  background no longer fails with `E_INTERNAL` (`a report with status running
  must carry a job`): the report of the program has the status `running` and
  names the job, as the report of a single pipeline does. A read of a job with
  `jobs "<id>"` in a script, in `steps` and in `each` returns its state at once.
- `undo` with `on_conflict: partial` that finds items differing from the log
  fails with `E_LOG_CONFLICT` as before, but the message and the `warnings` of
  the preview now say that `partial` applies only to items released for space
  and name `force`, `restore` and `include_later` as the choices for
  differences.
- The conflict of an `undo` reports in `actual` the hash of a file that exists
  also when the log expected no hash (for example a file created again after a
  deletion), instead of `null`.
- The conflicts of an `undo` of the kinds `later_entry` and `created` (an entry
  that another program put into a directory of the operation) report in
  `actual` the hash of a file that exists, instead of `null`.
- `git.commit` without `staged`, `all` or `paths` (and without `amend`) fails
  with `E_MISSING_PARAM` instead of `E_PARAM_CONFLICT`; the problem
  `missing_selection` is unchanged, and a conflict of the three keeps
  `E_PARAM_CONFLICT`.
- The first line of a result no longer says `next: cursor c_…`, which `next`
  refuses (`E_INVALID_VALUE`): it says `more: next` when a continuation exists
  (`c3`, the form that `next` takes and the field `continuation` of the report
  describes) and nothing otherwise; the cursor of a page stays a field of the
  JSON report. When the result is larger than `continuation.max_size` and no
  continuation is kept, the note `limit_reached` says so and names the fix:
  narrow the query or raise the limit. `next` takes the `limit` of the call as
  the size of the part, as it takes a count.
- The text of the result of `recipe save` and `recipe remove` names the recipe
  file by its absolute path, also when the file lies in `base`, instead of a
  path relative to `base` such as `.nurt.recipes.toml`.
- `copy` of a file keeps the permission bits of the source whatever the umask
  of the process: a file with mode `0640` was copied with mode `0600` under a
  umask of `0077`, because the bits were given to the creation of the copy and
  the umask removed them; the bits are now set on the copy after the data.
- `copy` of a read-only file (mode `0444`, for example the objects of `.git`)
  and `write` with `file_mode: "0444"` no longer fail with `E_PERMISSION` from
  `open_in_place` on the temporary file: the temporary file is opened with the
  write bit of its owner and gets its final mode on the same handle before it is
  switched in, and `privilege: elevated` is no longer proposed for it. A
  temporary file of a copy is registered before it is created, so a failure
  removes it.
- `code.references` with a directory in `path` no longer fails with `E_IO`
  `is_a_directory`: with `symbol` and `language` the file below the directory
  that defines the symbol is the target and the directory is the project root.
  A directory without `symbol` fails with `E_MISSING_PARAM`.
- `recipe save` compiles the program with the `base` of its call, so a recipe
  with a relative path is saved when the call gives `base`; without `base` the
  call still fails with `E_PATH_RELATIVE`. The documentation of `recipe` states
  that a relative path resolves against the `base` of the call that uses the
  recipe and that `base` is an option of the call, not a parameter of `recipe`.
- The documentation of `params` of a script states that a host gives the values in
  the argument `params` of the tool `nurt` and of the method `run`, an object
  of the envelope and not of the options of the call (a host built before 0.1.9
  rejects it as an unknown field).
- The documentation of `undo` states how long an operation can be undone: 30
  minutes by default (`nurt-trash.max_age`), shown by `history` in `expires`.
- `lines` of a UTF-8 file reads only the start of the file when the rest of the
  program uses only its first records and needs no entity tag (`first 5`, the
  page limit of the call): a file of 50 MiB gave its first lines after about 10
  seconds, because the whole file was read, hashed and decoded.
- The text of a report writes the notes of the severity `info` that only tell
  the context of the run, `detection_scope` and `post_stages_deferred`, at the
  verbosity `detailed` only. A `detection_scope` note that asks for action has
  a higher severity: the skipped detection is a `notice`, the stopped scan a
  `warning`. The JSON report is unchanged.

### Fixed

- The next step of `git.stage` and `git.restore` for a file without hunks names
  the root of the repository and the absolute path of the file, so it runs as
  written.
- The report of an effect that was not applied, such as a write rolled back by
  `validate: reject`, no longer carries the notes `overwrote_existing`,
  `file_emptied` and `size_shrunk` of the plan: nothing was replaced, emptied
  or shrunk.

## [0.1.9] - 2026-12-09

The version 0.1.8 was not published on GitHub; its changes are released with
0.1.9.

### Changed

- `run` adds the paths that its command line names outside `watch` to the
  watched scope, so that `undo` restores them; a removing or overwriting
  program that names a system directory or a tree of more than 2000 entries is
  announced as irreversible and needs the approval. The preview has the field
  `outside_watch`, and the note `detection_scope` says that changes outside
  `watch` are not recorded and cannot be undone.
- `E_APPROVAL_REQUIRED` says that the change cannot be undone and carries
  `irreversible: true` for an irreversible effect; the confirmation of `erase`
  says that `undo` cannot bring the targets back.
- `retry` without `wait` starts the job again in the background and returns its
  job record once the start is confirmed, as `run background: true` does; a
  long program no longer holds the call. `wait:` keeps its meaning.
- `redo` accepts the number of the undone operation as well as the number of
  the undo that undid it.
- A preview of `mount` fails with `E_NOT_FOUND` when the device, given as an
  absolute path, or the mount point does not exist, and with
  `E_INVALID_VALUE` when the mount point is not a directory (Linux, macOS).

### Fixed

- The release build of the aarch64 Linux targets (gnu and musl) with `zig cc`
  no longer passes `--export-dynamic-symbol`, which the linker of zig rejects
  (`packaging/release/zig-cc-aarch64-linux-gnu.sh`,
  `packaging/release/zig-cc-aarch64-linux-musl.sh`).
- `select name, mount` keeps `mount` as the second field: after the comma is
  removed, a command name in the place of a parameter that collects several
  arguments (`select FIELDS...`) is no longer read as a new stage.
- A preview of `package.remove` of a package that is not installed says that
  nothing matched and runs no program; a preview of `package.*` no longer needs
  the superuser, which only the change itself requires.
- A preview of `start`, `enable` and the other service commands counts one
  target for one service; the planned and the final `effect` records of the
  same targets are no longer added up.
- The state line of a change with one side (`accounts.create`, `route_add`,
  `power.*`) names the other side `absent`; `clock.set` shows the time of the
  clock before the change.
- `ws.connect`, `net.tcp`, `net.udp` and `http.serve` no longer add the note
  `nothing_matched` to the records they received.
- `accounts.modify` reads and records the whole comment field of an account,
  commas included, so the preview shows it and `undo` restores it.
- `E_ARITY` counts the positional parameters that are given by name and names
  them, instead of saying that the command takes 0 positional arguments.
- An unknown parameter is no longer corrected to a parameter that cannot take
  its value (`cell: 3` is not `cell_type: 3`); the error is `E_UNKNOWN_PARAM`.
- The help line of an error names the topic once (`help directory.find`, not
  `help help directory.find`).
- The summary of `network.interfaces` names the field `up`, which the records
  have, instead of `state`.
- `git.diff` writes the lines `old mode` and `new mode` only when the mode
  changed.
- `code.actions` lists an action that the language server returns for several
  diagnostics once.
- A preview of `trash.pin` counts the available entries it would pin or
  release instead of saying that nothing matched.
- `sysctl.set`, `groups.*`, `accounts.*`, `mount`, `unmount` and `modules.*`
  write a journal entry, so `undo` and `redo` can name them (Linux). `undo`
  also gives back the files such a change edited or removed: the persistent
  kernel parameter file, `/etc/fstab` and the home directory of a removed
  account. The undo of `accounts.create` removes the account and keeps its home
  directory. A scheduled shutdown is undone by `power.cancel`, which cannot be
  redone.
- `idle_timeout` of `run` no longer ends a program that waits for a file lock
  that another process holds, or sits in an uninterruptible disk wait: such a
  program is not idle, and `timeout` still ends it (Linux). A `run` inside
  `steps` that a limit ended records the files it changed before the entry is
  rolled back, so the rollback restores them.

- A `.nurt-rescue` directory is no longer created next to a file of the user
  when the trash of the volume cannot keep its previous content: the content
  goes to the directory beside the trash of the volume or to the state
  directory. The directory and its `tmp` directory are removed with the last
  file in them, and `remove` and `erase` accept an empty `.nurt-rescue`
  directory left by an earlier version, also inside a tree.

- `undo` and `redo` keep what the first version lost: the modification time of
  a file written in place (a file with several names), the holes of a sparse
  file, a removed pipe, socket or device node, and the modification time of a
  symbolic link they recreate. A dangling symbolic link belongs to the volume of
  its directory, so removing it and redoing the copy of a tree that holds it no
  longer fail.

- `undo` of an operation made with `privilege: elevated` reads the copy of a
  file of the administrator that the trash of the account keeps: the copy now
  belongs to the account, with the permission bits of the file, so the account
  can restore it and nobody else can read it.

- `undo`, `redo` and every change of many files no longer read the mount table,
  the block device attributes and the table of file system identifiers once per
  file: the description of a volume is kept for five seconds and shared by the
  paths of one mount (Linux). Undoing the copy of a tree of 3 000 files took
  167 s and reads of 1 GB of metadata, and now takes seconds.

- Conformance of the bash and sh interpreter (`nurt-shcompat`) with real bash 5
  and dash. A corpus of scripts with the output of the reference shells
  (written by
  `tools/shcompat/conformance.py`) is run by the integration test
  `conformance`. The interpreter now matches bash in these behaviours:
  `cd ""` fails with `null directory`; a bad substitution, a failed
  assignment and an arithmetic error abandon the command and are reported when
  the word is expanded, not when the text is read; a command string ends with
  status 127 after an unbound variable; an unbound variable inside a nested
  command substitution ends only that substitution; syntax errors print the
  offending line, the construct that the end of the text left open and the
  `-c`, `eval` and sourced-file context; usage lines follow the messages of
  invalid options; `shift`, `exit`, `return`, `break` and `continue` return the
  statuses of bash; the `ERR` trap is not inherited by functions without
  `set -E`; `LINENO` follows `eval` and traps; a command that cannot start is
  reported after its redirections took effect. Further: associative arrays
  are listed in the order of the hash table of bash; a script read from the
  standard input is read command by command, so that a command that reads the
  standard input takes the lines after it; extended pattern groups outside
  `[[ ]]` are read only while `shopt -s extglob` is on at the time the line is
  read; `${var/pattern/replacement}` keeps `&` literal when it is quoted;
  a process killed by a signal is reported with the description in a column of
  27 characters and the text of the command; `wait` returns at once with the
  status 128 plus the number of a signal that has a trap; `set -e` is not
  applied to the status of a group, loop, `if` or `case` as a whole;
  `readonly -f`, `unset -n`, `OPTERR=0`, `POSIXLY_CORRECT` with `--posix`,
  `printf` widths in bytes in the C locale, and `ulimit -a` follow bash.

- On Windows a path whose segment is a name that Windows reserves for a device
  (`aux.txt`, `CON`, `COM1`, `LPT9`) or that ends in a dot or a space fails
  with `E_PATH_FOREIGN` before any change, instead of writing an entry that
  Windows cannot open.
- On Windows a target written in the native form (`C:\work\a.txt`) lies
  in the free zone of its root, so `schedule.create` and the other changes in
  the temporary directory no longer need the approval for it.
- A Windows path whose last separator escapes the closing quote
  (`find "C:\proj\src\" glob: "*.go"`) is closed before the named argument
  (rule `L08`) and runs as `find "C:/proj/src" glob: "*.go"`, instead of
  failing with `E_SYNTAX`.

## [0.1.8] - 2026-12-06

### Added

- `node:vm` contexts and `worker_threads` of the Node host. `vm.createContext`,
  `runInContext`, `runInNewContext`, `Script.runInContext` and
  `compileFunction` with `parsingContext` run in a separate realm of the engine
  with its own built-ins, whose global reads and writes the contextified
  object; `timeout` ends a script with `ERR_SCRIPT_EXECUTION_TIMEOUT`,
  `vm.constants.DONT_CONTEXTIFY` and `vm.measureMemory` work. `Worker` runs a
  file or `eval` code on its own thread with its own runtime and loop:
  `workerData`, `argv`, `env`, `parentPort`, `postMessage` with transfer
  lists of `ArrayBuffer` and `MessagePort`, `SharedArrayBuffer` with
  `Atomics`, the events `online`, `message`, `error` and `exit` with the exit
  code, and `terminate()`, which also stops a busy loop. `MessageChannel`,
  `MessagePort`, `BroadcastChannel` and `receiveMessageOnPort` work within a
  thread and between threads. `process.stdout` and `process.stderr` are
  `Writable` streams of the library, created on the first access, so `pipe`
  into them works.
- `process.stdin` of the Node host, created on the first access as in Node
  and typed by descriptor 0: `tty.ReadStream` for a terminal, `net.Socket`
  for a pipe or a socket, `fs.ReadStream` for a file and a `Readable` that
  ends at once otherwise. `data`, `end`, `readable`, `for await`, `pipe`,
  `setEncoding`, `pause`, `resume`, `unref` and `readline` work on Linux and
  Windows, and a script that never reads `process.stdin` ends at once.
- `node:crypto` and `crypto.subtle` of the Node host without the OpenSSL
  library of the system, on the RustCrypto crates. Ciphers: AES-ECB, CBC, CFB,
  CFB8, OFB, CTR and GCM in 128, 192 and 256 bits, AES-KW, ChaCha20 and
  ChaCha20-Poly1305 with `setAAD`, `getAuthTag`, `setAuthTag` and
  `setAutoPadding`; `getCiphers`, `getCipherInfo` and `getCurves`. Keys:
  `createPrivateKey`, `createPublicKey` and `createSecretKey` from PEM, DER
  (PKCS#1, PKCS#8, SEC1, SPKI, encrypted PKCS#8 and the legacy `DEK-Info` form)
  and JWK for RSA, RSA-PSS, EC P-256, P-384 and P-521, Ed25519 and X25519,
  `KeyObject.export` in all these forms with a passphrase, `equals` and
  `asymmetricKeyDetails`. `generateKeyPair(Sync)`, `generateKey(Sync)`,
  `generatePrime(Sync)` and `checkPrime(Sync)`. Signatures: `sign`, `verify`,
  `createSign` and `createVerify` with RSA PKCS#1 v1.5 and PSS, ECDSA in DER and
  IEEE P1363 form and Ed25519; `publicEncrypt`, `privateDecrypt`,
  `privateEncrypt` and `publicDecrypt` with OAEP (`oaepHash`, `oaepLabel`),
  PKCS#1 and no padding. Key agreement: `diffieHellman`, `createECDH`,
  `ECDH.convertKey`, `createDiffieHellman` and `getDiffieHellman` with the
  groups `modp1` to `modp18`. `scrypt`, `hkdf` and `X509Certificate` with its
  names, alternative names, `infoAccess`, dates, fingerprints, `checkHost`,
  `checkEmail`, `checkIP`, `checkIssued` and `verify`; `toLegacyObject()` and
  `tlsSocket.getPeerCertificate()` return the keys of Node in its order,
  `infoAccess` included. `crypto.subtle` gives
  `digest`, `importKey`, `exportKey`, `generateKey`, `sign`, `verify`,
  `encrypt`, `decrypt`, `wrapKey`, `unwrapKey`, `deriveBits` and `deriveKey`
  for these algorithms, HMAC, HKDF and PBKDF2; a failed operation rejects with
  `OperationError`. The error codes and messages follow Node 26.14.0, and the
  binding exports the constants `kKeyVariant*`, `EVP_PKEY_*`,
  `OPENSSL_EC_*` and `X509_CHECK_FLAG_*`. DSA (`dsa` crate, FIPS 186-4
  parameter generation, DER and IEEE P1363 signatures), DH key objects
  (`generateKeyPair('dh')` with a group, a prime or a prime length, and
  `diffieHellman` with the result padded to the prime length), Ed448 and X448
  (`ed448-goldilocks` crate, Ed448 with a context), ML-DSA-44, ML-DSA-65 and
  ML-DSA-87 (`aws-lc-rs` crate) and ML-KEM-512, ML-KEM-768 and ML-KEM-1024
  (`ml-kem` crate, `encapsulate`, `decapsulate` and the `subtle` methods of
  encapsulation) work in PEM, DER, JWK (OKP and AKP) and the raw formats that
  Node accepts for each type. ML-DSA signs only with an empty context; a
  non-empty `context` gives `ERR_CRYPTO_OPERATION_FAILED`. Digests: SHA3-224,
  SHA3-256, SHA3-384 and SHA3-512, SHAKE128 and SHAKE256 with
  `outputLength`, cSHAKE, KMAC128 and KMAC256, TurboSHAKE128 and
  TurboSHAKE256 and KangarooTwelve (KT128, KT256) on the permutation of the
  `keccak` crate, also in HMAC, PBKDF2 and HKDF; `crypto.argon2`,
  `argon2Sync` and Argon2d, Argon2i and Argon2id of `subtle` on the `argon2`
  crate, with associated data up to 32 bytes.
- Web Storage of the Node host: `localStorage`, `sessionStorage` and `Storage`
  are globals unless `--no-experimental-webstorage` (or `--no-webstorage`) is
  given, as in Node 26.14.0. `localStorage` keeps its data in the SQLite file of
  `--localstorage-file`, with the schema of Node, so a file written by Node
  reads back and the reverse; without the option the getter warns once and
  returns `undefined`. Keys and values are stored as UTF-16, the quota of 10 MiB
  raises `QuotaExceededError`, and the indexed and named property access of a
  storage object works.
- `process.report.writeReport([file][, error])` writes the diagnostic report
  as JSON to the file `report.YYYYMMDD.HHMMSS.<pid>.0.<n>.json` in the report
  directory or the working directory, to a given file, or to `stdout` or
  `stderr`, and prints the messages of Node on the standard error.
- `new net.Socket({ fd })` and `server.listen({ fd })` take over an open TCP
  socket descriptor on Linux and macOS: a connected socket becomes the stream
  of the socket, a listening one accepts connections.
- `fs` on Windows turns an operating system handle into a file descriptor
  (`handleToFd`).
- Messages of `child_process` with `serialization: 'advanced'` keep `Buffer`
  and the typed arrays as their own types.
- Performance histograms of the Node layer: `perf_hooks.createHistogram()` with
  `record`, `recordDelta`, `recordCorrected`, `add`, `subtract`, `reset`,
  `snapshot`, `diff`, `min`, `max`, `mean`, `stddev`, `count`, `exceeds`,
  `percentile`, `percentiles` and the `BigInt` forms, with the bucket layout of
  HdrHistogram that Node uses, and `perf_hooks.monitorEventLoopDelay({ resolution })`
  with `enable` and `disable`, which samples the event loop on an unreferenced
  interval timer and so does not keep the process alive. `timerify` with a
  `histogram` works. `export`, `import`, the confidence intervals, the tests of
  two histograms, `qrde`, the buckets, the moments, a non-zero `halfLife` and
  `samplePerIteration` throw `ERR_METHOD_NOT_IMPLEMENTED`.
- `URLPattern` of the Node layer according to the URL Pattern Standard: the
  constructor with a pattern string, a `URLPatternInit` object, `baseURL` and
  `ignoreCase`, `test`, `exec` with the groups and the `inputs`, the
  component properties and `hasRegExpGroups`; an invalid pattern throws a
  `TypeError` with the code `ERR_INVALID_URL_PATTERN`.
- `JSStream` and `StreamPipe` of the Node layer: a `Duplex` that is not a socket
  can be wrapped by `internal/js_stream_socket` (`tls`, `http2`), and
  `StreamPipe` connects two stream handles without JavaScript in the data path
  (`start`, `unpipe`, `isClosed`, `pendingWrites`, `onunpipe`).
- The IPC channel of child processes of the Node layer on Linux and macOS:
  `child_process.fork` with `serialization: 'json'` or `'advanced'`,
  `spawn` with an `'ipc'` entry in `stdio`, `child.send`, `process.send`, the
  events `message`, `disconnect` and `exit`, `process.connected`,
  `process.disconnect()` and `child.disconnect()` work as in Node 26.14.0.
  The channel is a socket pair; the child finds it in `NODE_CHANNEL_FD` and
  `NODE_CHANNEL_SERIALIZATION_MODE`, and opens it on the first use of
  `process.send`, `process.channel`, `process.connected`,
  `process.disconnect` or of a `message` or `disconnect` listener. `spawn`
  connects the `stdio` entries from index 3 on. Sending a handle with
  `send(message, handle)` fails with `ERR_METHOD_NOT_IMPLEMENTED`. On Windows
  `spawn` with an `'ipc'` entry returns `UV_ENOTSUP`, because the named pipe
  channel is not implemented.
- `nurt.exe` on Windows exports the Node-API symbols (`napi_*`,
  `node_api_*`, `uv_*`) by name, so add-ons built with napi-rs and
  node-addon-api resolve them from the running program: the build script reads
  the list from the sources of `nurt-napi`, passes `/EXPORT:` to the MSVC
  linker and a `.def` file to the GNU linker, and the test `napi_exports`
  checks the list against the sources and the export table of the program.
- The call of a function inside an expression (`filter`, `assert`, `select`,
  the condition of `when`, the value of `return`) takes named arguments after
  the positional ones, as the call written as a statement does:
  `when scale(3, n: 2) == 6 { … }`, `f(x: 3, n: 2)`. Before, such a call was
  `E_SYNTAX` (`expected "," or ")", found ":"`). The surface tree has the
  optional member `names` in the node `call`: the names of the last arguments.
  A call without named arguments has no `names` member, so the tree, its
  canonical text and its `ast_hash` stay as they were, and a document written
  before the member existed stays valid; the version of the format stays 1.2.
  The binder gives each named argument to the parameter of that name and fills
  a skipped parameter with its default; an unknown name is `E_UNKNOWN_PARAM`, a
  parameter given twice `E_PARAM_CONFLICT`, a positional argument after a named
  one `E_SYNTAX` (`positional_after_named`). The built-in functions of
  expressions have no named parameters: a named argument in their call is
  `E_UNKNOWN_PARAM`. In variant B a call with named arguments that is the whole
  value of a stage argument reads as a sub-pipeline, and the printer refuses to
  print it there.

- The tool `nurt` (MCP, and every format of `nurt-tooldef`) takes the argument
  `params`: an object with the values of the parameters of a program that
  starts with `params { … }`, by name, as `nurt run file.nurt` takes them from
  the command line. A program with parameters without defaults can now be run
  through the tool. The values are checked against the declaration before any
  effect, as for the command line.

- `git.init` creates a repository in a new directory or in an existing one
  without a repository (`bare: true` for a bare repository, `initial_branch`
  for the first branch; without it `init.defaultBranch`, else `master`). Undo
  removes the new directory, or only `.git` of an existing one. A directory
  that already holds a repository is refused with `already_repository`, where
  `git init` would reinitialize it; a bare repository needs a path that does
  not exist.
- `trash.pin` that pinned or released entries counts them as targets in the
  first line (`2 targets`) instead of saying `nothing matched`, and the same
  holds for the other commands whose effect record states a number of targets
  without listing changes (`suspend`, `stop`). A call whose entries are all
  unavailable fails with `E_LOG_NOOP` and the numbers.
- The limits of the trash are also applied after a commit, once the review
  interval has passed since the last review, so that a long-running process
  (the MCP server) no longer keeps entries over the limits until its next
  start. `log.status` reports `entries_in_active_sessions` and `session_idle`
  (the entries of a session that has not ended are exempt from the step and
  age limits), and the sizes have one definition: `bytes`, `bytes_physical`,
  `bytes_expiring` and `bytes_reclaimable` in `log.status` and `trash.limits`,
  and `bytes_expiring` next to `trash_bytes` and `reclaimable` in
  `trash.space`.
- `sql` creates the database file when a change names a file that does not
  exist and its directory does; the report lists the file as `create`, a
  preview shows it, undo removes it, and a statement that fails leaves no new
  file behind. A read of a missing file stays `E_NOT_FOUND`; a missing
  directory is `E_NOT_FOUND` with the problem `parent_missing`.
- `git.merge`, `git.rebase` and `git.pull` take `sign` (`auto`, `true`,
  `false`), as `git.commit` does, and sign the commits they create through the
  one path of `git.commit`: `auto` follows `commit.gpgSign`. A merge commit
  (also the one of `action: continue`) and every replayed commit of a rebase
  carry the signature; a rebase with `commit.gpgSign` set no longer fails with
  `E_GIT_SIGN`. `git.commit` takes `sign: auto` too.
- The signing programs of Git run: `gpg.ssh.program` (`ssh-keygen -Y sign -n
  git`, with `-U` for a `key::` literal), `gpg.ssh.defaultKeyCommand` (names the
  key when `user.signingKey` is not set) and, for `gpg.format = x509`,
  `gpg.x509.program` (`gpgsm` by default). Without `gpg.ssh.program` an SSH
  signature is still made in process. A program that the format does not use
  is reported as `signing_program_ignored`. The signing programs start in the
  work tree of the repository, as git starts them, so that a program named by
  a path relative to the work tree is the one that git runs.

- `log.status` takes `scope` (`session`, `account`, `all_accounts`), as
  `trash.purge` does. The counts (`entries`, `bytes`, `oldest`, `oldest_id`)
  cover the entries of the account of the call by default, no longer those of
  every account that shares the volume; `scope: all_accounts` counts them all
  and needs `privilege: elevated` (`E_PRIVILEGE` otherwise). The limits are
  those of the volume whichever scope is given.

- `+` joins a text with a number or a truth value, in either order, as text
  (`"n=" + 1` is `"n=1"`), and the function `text(value)` is the name of
  `to_text(value)`. The error of `+` on other operands lists the types that it
  accepts.

- The journal has two parts: the command log `nurt.log` (sequence, index of
  the operations and lock of the account) and the trash `nurt.trash` (the
  entries with the previous content, one per volume). After `sudo nurt setup`
  they lie in `/var/lib/nurt.log/<uid>`, `/var/lib/nurt.trash/<uid>` and
  `<mount>/.nurt.trash/<uid>`; without it in `.nurt/nurt.log` and
  `.nurt/nurt.trash` at the highest writable directory of the volume.
- The subcommand `nurt setup` prepares the system directories of the command
  log and of the trash: roots of the administrator with mode `0711` and the
  directory of the calling account with mode `0700`.

- The Node host loads native add-ons: `process.dlopen` and `require` of a
  `.node` file open the library and call `napi_register_module_v1`. The new
  crate `nurt-napi` implements Node-API version 10 (values, objects,
  functions, classes, wraps, references, buffers, typed arrays, promises,
  async work, thread-safe functions, cleanup hooks); `nurt` exports the
  `napi_*`, `node_api_*` and `uv_*` symbols on Linux and macOS. Add-ons such as
  `lightningcss` and the binding of `rolldown` load and run.
- The Node host has the bindings `serdes` (V8 serialization format 15, used by
  `v8.serialize` and `v8.deserialize`),
  `v8`, `heap_utils`, `internal_only_v8`, `tls_wrap`, `js_stream`, `locks`
  (Web Locks), `block_list` (`net.BlockList`, `net.SocketAddress`), `http2`
  (constants and settings), `stream_pipe`, `webstorage`, `report`
  (`process.report`), `watchdog` and `ipc_serdes`, and the certificate store
  functions of `crypto` that `tls` reads at load (bundled, system and extra
  certificates, `NODE_EXTRA_CA_CERTS`).
- `node:http2` works on the crate `h2` 0.4.20: `http2.connect`,
  `http2.createServer` and `http2.createSecureServer` (ALPN `h2` through the TLS
  of the host, and `h2c`) with `request`, `respond`, the events `stream`,
  `response`, `data`, `end` and `trailers`, `waitForTrailers` and
  `sendTrailers`, concurrent streams, `settings`, `ping`, `goaway` and
  `close`; `curl --http2` and `fetch` (which `undici` sends over HTTP/2 when
  the server selects `h2`) work. The engine polls `h2` by hand over byte buffers
  on the loop thread, so no runtime and no thread is added. Server push
  (`pushPromise`), priorities, `ALTSVC` and `ORIGIN` frames, `respondWithFD`
  and changing the settings of a running connection are not available.
- TLS in the Node host runs on `rustls` with the `aws-lc-rs` provider; the
  OpenSSL library of the system is not used. `tls.connect`, `tls.createServer`,
  `https.get`, `https.createServer` and `fetch` over HTTPS work: the client
  sends the server name (SNI) and offers ALPN, verifies the certificate chain
  against the store (system certificates, `ca`, `NODE_EXTRA_CA_CERTS`) and
  reports the OpenSSL names of the failures (`CERT_HAS_EXPIRED`,
  `DEPTH_ZERO_SELF_SIGNED_CERT`, ...) in `authorizationError` or as an error
  under `rejectUnauthorized`; the host name is checked by
  `tls.checkServerIdentity`. A server takes a PEM key and certificate, selects
  the context with `SNICallback` and `addContext`, negotiates ALPN and can
  request a client certificate. `getPeerCertificate`, `getProtocol`,
  `getCipher` and `alpnProtocol` report the connection. `SecureContext` honors
  the protocol range, the cipher list, `ca`, `cert` and `key`; encrypted keys,
  PKCS#12 bundles, session resumption, OCSP stapling, renegotiation,
  pre-shared keys and `ALPNCallback` are not available.
- The global `WebAssembly` of the Node host runs on `wasmtime`: `Module`
  (`imports`, `exports`), `Instance`, `Memory` (the `buffer` is an
  `ArrayBuffer` over the memory of the module, replaced after `grow`), `Table`
  of functions, `Global`, `validate`, `compile`, `instantiate` and the errors
  `CompileError`, `LinkError` and `RuntimeError`; functions of JavaScript can be
  imported, an exception of such a function leaves the module unchanged, and
  64-bit integers are `BigInt`. The global is an accessor that builds the
  namespace on the first use, so the engine does not start with `node -e 1`.
  `node:wasi` (`wasi_snapshot_preview1`) runs on it: arguments, environment,
  clocks, random bytes, standard streams, files and directories below the
  preopened directories, `poll_oneoff` for clocks and `proc_exit`. Threads,
  shared memories, exceptions and tables of `externref` are not available.
- `fetch` works over HTTP, HTTPS and HTTP/2: it needs the parser `llhttp` of
  `undici`, which is a WebAssembly module, and a
  `WeakRef` that keeps its target until the end of the job as the specification
  requires (the engine freed the target of `new WeakRef(value)` at once, so
  `fetch` resolved with `undefined`).
- `fetch`, `FormData`, `Headers`, `Request`, `Response`, `WebSocket`,
  `EventSource`, `MessageEvent`, `CloseEvent` and `ErrorEvent` are globals of
  the Node host: the bundle `undici` of Node.js 26.14.0 is embedded (MIT
  license in `NOTICE`) and loaded on the first use. `prettier`, `eslint`, `tsc`
  and `vite build` run on a model project (criterion C12).
- Sockets of the Node host that did not exist before: `net` listens and
  connects on Unix domain sockets (`listen('/path.sock')`,
  `connect({ path })`, `http.createServer().listen(path)`,
  `http.request({ socketPath })`, abstract names on Linux, `readableAll` and
  `writableAll`, removal of the socket file on close, `unref()` of a server);
  `dgram` works over UDP (`udp4` and `udp6`, `bind`, `send` with a list of
  buffers, `message` with `rinfo`, `connect` and `disconnect`, `address()`,
  `setBroadcast`, `setTTL`, `setMulticastTTL`, `setMulticastLoopback`,
  `setMulticastInterface`, `addMembership` and `dropMembership`, the buffer
  sizes, `ref` and `unref`); `dns` queries servers directly (`resolve4` and
  `resolve6` with `ttl`, `resolveMx`, `resolveTxt`, `resolveSrv`,
  `resolveNs`, `resolveCname`, `resolveCaa`, `resolvePtr`, `resolveSoa`,
  `resolveNaptr`, `resolveTlsa`, `resolveAny`, `reverse`, `dns.promises`,
  `Resolver.setServers`, `getServers`, `cancel`) with the error codes of
  Node (`ENOTFOUND`, `ENODATA`, `ECONNREFUSED`, `ETIMEOUT`, ...), and
  `dns.lookupService` returns the host name and the service name of the
  system. `addSourceSpecificMembership` and `dropSourceSpecificMembership`
  work for IPv4 on Linux (`ip_mreq_source`); DNSSEC is not available. Windows
  named pipes (`\\.\pipe\name`) use overlapped I/O behind the same methods
  (`listen`, `connect`, `http` over a pipe, `unref()`); on Windows `dgram`
  also reads and sets the buffer sizes and honours `reuseAddr`, `ipv6Only`
  (an IPv6 socket is dual-stack without it) and `disconnect`, while
  `reusePort` gives `ENOTSUP` as libuv does, and a receive error
  `WSAECONNRESET` or `WSAENETRESET` after a failed send is ignored. A pipe has no half-close: an
  `end()` on a server connection disconnects the client, and an `end()` on a
  client connection only flushes.

### Changed

- README: added the badges for the version, the license and the status of the
  `ci.yml` workflow, a maintainer line, an animation of an undo recorded with
  the `nurt` executable (`branding/readme/`, reproducible with
  `branding/readme/record-undo-demo.py`) and the section "Installation" with
  the commands of the installation instructions on the website (installation
  scripts, package managers, release archives) before "Building from source".
- The checks have two levels. The Danaco program `danaco-project-verify`
  (engine `danaco_verify`) verifies pull requests, commits, branches and merges
  locally: the git hooks `pre-commit` and `pre-push` in `.githooks`
  (`core.hooksPath=.githooks`), the script `tools/verify/verify.py`, the
  configuration `.github/verify.json` (mode `report`) and the exceptions in
  `.github/verify-exceptions.tsv`. The agent runs it by hand with
  `danaco-project-verify --level pre-push` (or with the MCP tool
  ProjectVerify), and after the level `full` or `release` it posts the commit
  status `danaco/verification` (`--post-status`). On GitHub remain
  `branch-policy.yml`, the workflows that publish packages and the full run.
  The full run runs the same checks as the local checks of a release: repository hygiene,
  ShellCheck, actionlint, the commit check of `origin/main..HEAD`, formatting,
  Clippy with `-D warnings`, the tests of the workspace on Linux, Windows and
  macOS, the coverage, the differential tests, the documentation build, the
  dependency policy with the advisories, the cross-target checks and the
  clean-machine acceptance of the Node.js host on Linux
  (`tests/acceptance/linux/node.sh`). The workflows `ci.yml`, `bindings-*`,
  `integrations-*` and `bench-oracles` start only on request
  (`workflow_dispatch`): once, at the release, on the head of the branch
  `release-X.Y.Z` (`gh workflow run <file> --ref release-X.Y.Z`). The run goes
  in parallel with the release and does not hold it; a defect that its result
  shows is fixed by a new pull request. A push, a pull request, a
  merge group and a schedule no longer start them; the daily run at 04:17 UTC
  and `NURT_PROPTEST_FULL=1` in continuous integration are removed, and
  `NURT_PROPTEST_FULL=1` stays available for a local run. A new security
  advisory stops the full run. The trigger `release: published` stays in the
  workflows that publish packages (`bindings-python`, `bindings-dotnet`,
  `bindings-java`, `integrations-containers`, `integrations-devcontainer` and
  `integrations-vscode`). All workflows use the toolchain of
  `rust-toolchain.toml`, a cache of the cargo registry and of the build
  directory, a `concurrency` group that cancels an older run of the same
  branch, and read-only permissions. The workflow `hygiene.yml` is merged into
  `ci.yml`.
- The source copies of the workflows in `bindings/*/ci`, `integrations/*/ci`
  and `bench/oracles/ci` equal the installed files in `.github/workflows`
  except their `Module` and `Responsibility` lines.
- The conventions of branches and releases, `tools/release/README.md`,
  `tools/release/full-check.sh`, `CONTRIBUTING.md` and the quality pages of
  the website (English and Polish) describe the two levels of checks: the
  local verification by `danaco-project-verify` of pull requests, commits,
  branches and merges, and the full run that is started manually once for a
  release and runs in parallel with it. They name the jobs of `ci.yml` instead of the
  removed `hygiene.yml`.
- Criterion C18 of the Node host records the size of the executable without
  a limit: the gate of a growth of at most 12 000 000 bytes relative to 0.1.5
  is removed from `spec/node.md`, `bench/suites/gates.toml` and the acceptance
  scripts, which no longer take `NURT_BASELINE_SIZE` or `-BaselineSize`.
- `code.definition` and the other commands that take `line` and `column`
  refuse a `column` outside the line (from 1 to one past the last character)
  with `E_INVALID_VALUE` that names the width of the line, instead of passing
  the position to the language server. `code.symbols` with `source: auto`
  answers by syntax analysis when the language server finds no symbol (with a
  `semantic_fallback` note), keeps the symbols of the server when a root
  reaches its files through a link, fails with `E_NOT_FOUND` for a path that
  does not exist and with `E_INVALID_VALUE` for a pattern given as a path.
- The schedule commands find the background service the way `host` does (the
  heartbeat file and the answer on `service.sock`): the command line registers
  the link of the service with the engine, so `schedule.create` of a running
  service no longer reports `service_not_running`. The reason of a schedule
  that is paused, completed or expired is that state, `paused` for a paused
  one, whether or not the service runs. `schedule.run` takes the label of a
  schedule as well as its identifier (a label that names several schedules
  fails with the identifiers), and a run made by the console without the
  service is recorded in `schedule.history` with `trigger: manual`.
- The short signatures of `help`, of the core description and of the group
  descriptions show the required parameters, the groups of mutually exclusive
  parameters (`paths`, `all` and `staged` of `git.commit` are one group of the
  catalog) and the key parameters of `run` (`background`, `show`, `tail`,
  `watch`) before the other named parameters, never cut a group, and end with
  `…` when they leave parameters out. A test keeps the short signatures in step
  with the parameter schema of every command.
- `info` of a path that does not exist gives an `entry` with `exists: false`
  and only the path and name fields: it no longer carries `type: file`, `size`
  zero, the Unix epoch as `modified`, or a `stem` and an `extension` taken from
  the name. The text view shows `path` and `exists` only. In the contract the
  fields `type`, `size` and `modified` of the record `entry` are optional
  (`Option` in `nurt_contracts::record::Entry`); the JSON form of an existing
  entry is unchanged.
- The warning `irreversible` is one short line per reason with the number of
  files (`irreversible  previous_content_not_kept  3 files  (first: a.txt)`);
  the complete descriptions stay in the JSON form and at the verbosity
  `detailed`. A file that a program created, a path below `__pycache__`,
  `.pytest_cache`, `.mypy_cache`, `.ruff_cache`, `.tox` or `.hypothesis` and a
  path ignored by a `.gitignore` file of its repository are no longer announced
  as lost; the entry of a change and the entry of the journal for the same
  file, and the total of `erase` next to its named files, are one entry.
- The name `journal` is gone from the interface: the store is the operation
  log (`nurt.log`) and the trash (`nurt.trash`), and the names say which one
  a command, a code or a record concerns. The commands are `log.status`
  (entries of the log, in place of `journal.status`) and `trash.space`,
  `trash.limits`, `trash.pin` and `trash.purge` (in place of `journal.space`,
  `journal.limits`, `journal.pin` and `journal.purge`); the catalog files are
  `log.toml`, `trash.toml` and `session.toml` and the help groups `log`,
  `trash` and `session`; the category of the commands of the store is `log`.
  The error codes are `E_LOG_NOOP`, `E_LOG_CONFLICT`, `E_LOG_PARTIAL`,
  `E_TRASH_EXPIRED` and `E_TRASH_CORRUPT`. The record `journal_state` is
  `log_state`; `free_without_journal` and `journal` of the record `volume` are
  `free_without_trash` and `trash`; the reasons of the report `journal_inactive`,
  `journal_oversize`, `journal_entries_expired`, `journal_error` and the note
  `journal_config_ignored` are `trash_inactive`, `trash_oversize`,
  `trash_entries_expired`, `trash_error` and `trash_config_ignored`. The
  subcommand and the build feature `journal` are `trash` (`nurt trash
  salvage`), the `nurt doctor` component is `trash`, and the variable
  `NURT_NODE_JOURNAL` is `NURT_NODE_UNDO`. An old name is an unknown command or
  code, as any other; the similar names that an error lists include the new
  one. The configuration section `[journal]` and the variables `NURT_JOURNAL_*`
  keep their names.

- The tables of `code.*` in the text and compact views no longer carry the
  entity tag `etag` of the file in every row: symbols show `name, kind, path,
  line, end_line, container, signature, text`, references `name, path, line,
  column, role, container, text` and notebook cells `path, index, cell_type,
  source, outputs_summary`. The `etag` stays in the JSON form, with `fields`
  and with the verbosity `detailed`.

- The note `deprecated_shell` is given once for a session, in the first report
  with a run of a shell, and is one line of at most 120 characters: the program
  of Nurt that replaces the line when it fits, a pointer to
  `help skill: "bash-migration"` when it does not. A program with several runs
  of a shell has one note, no longer one note for each run.

- The text of a response has one budget: `output.budget_chars`, 4000
  characters by default (the call parameter `budget_chars` overrides it, `0` is
  no limit). A text up to the budget is given whole: the output of a `run` is
  no longer cut to its last 5 lines, to its first and last 10 lines or to 4096
  bytes, and the head and tail of 20 and 40 lines are gone. A longer text is cut
  at the end of the last line that fits, ends with `more: next`, `next` gives
  the following 4000 characters of the same text and `next all` the rest. The
  text of a run, a job, a change and an error is cut by the budget as well. The
  keys `output.head` and `output.tail` now default to `0` (no limit of lines),
  `output.max_bytes` to `1048576` and the key `output.first_chars` is the
  earlier name of `output.budget_chars`. The whole output of a run stays in the
  spool file. A line longer than 4000 characters is cut and marked.
- A program on the terminal of the user is watched on events: a stop, a
  continue or the end of the program and the commands `fg`, `bg` and `kill`
  wake the terminal pump at once through a pipe that a handler of `SIGCHLD`
  feeds (installed with the first attached program, chained to the handler
  installed before it). The pump looks at the size of the window every 250 ms
  and otherwise sleeps, instead of waking every 50 ms. On macOS the wait for
  the end of a program is a `kqueue` event (`EVFILT_PROC`, `NOTE_EXIT`)
  instead of a repeated `waitid`.
- The crate `nurt-journal` is split into `nurt-log` (the sequence file, the
  index of the operations and the errors of the journal files) and
  `nurt-trash` (the entries, recovery, undo, redo and retention). The
  directories `.nurt-journal` and `.nurt-journal.noindex` of earlier releases
  are not recognised any more and their entries are not moved: the journal of
  this release starts empty in `nurt.log` and `nurt.trash`. The format version
  file of a trash directory reads `nurt-trash/1`, in the form `<name>/<version>`
  of the other formats.
- The journal moves the entries of `.nurt/nurt.trash` into the system trash
  once it exists, by renaming; the registry of the account translates the
  directories recorded in manifests and in the index. The files `seq` and
  `ops.jsonl` move into the command log directory when that directory
  changes.
- The default of `journal.dir_name` is `.nurt`.
- The repository keeps only `main`, one open branch `release-X.Y.Z` and the
  heads of the open pull requests into it. The workflow `Branch policy`
  retargets a pull request into `main` to the open release branch and fails
  when another branch, a second release branch or a pull request into another
  base exists; `CI` and `Repository hygiene` run in full after every merge
  into the release branch. A fix reaches `main` only with the release that
  contains it.
- `CI` compiles the tests of each system once into a nextest archive and runs
  them in three parts on three runners; `Test (<system>)` reports the build and
  the parts together. The coverage of Linux comes from the instrumented test
  run itself, so the separate coverage build is gone, and the critical crates
  are counted over the tests of the whole workspace. The jobs cache only the
  compiled dependencies (`Swatinem/rust-cache`), the test executables of
  Windows are linked with `rust-lld`, and the dependencies are built without
  debug information. A newer run of a branch cancels the older one also for
  pushes and manual runs. A pull request runs the tests of the packages it
  changes and of the packages that depend on them (`Test changed crates`).

### Fixed

- A change that the trash cannot keep is announced before it runs. A change
  whose previous content exceeds `journal.max_op_size` or the size budget with
  `journal.oversize = skip`, a change while the space service is stopped and a
  change on a volume that holds no trash and that no other volume serves are
  stopped with `E_APPROVAL_REQUIRED` and a plan whose irreversible markers name
  the limit and the way out; `approve: true` runs them without undo. A journal
  disabled by the configuration does not ask for an approval.
- A change that releases the trash entries of earlier operations to make room
  for its own names them in the marker `trash_entries_expired` of its result,
  the newest first. `history` shows `expires`, the earliest time at which the
  age limit expires an operation that can be undone, and `expired_by` (`ops`,
  `time`, `size`, `space` or `purge`) for an expired one. `undo` of an expired
  operation says why it expired (`E_TRASH_EXPIRED`, detail `reasons`).
- A volume of a class that holds no trash falls back to every other trash of
  the account, not only to the one on the volume of the state directory, and
  the cascade of preservation paths keeps the content in a file when no trash
  serves it.
- The report of an operation that changes no file but is recorded
  (`git.reset` with `soft` or `mixed`, `git.stash` with `drop`, `git.restore`
  of the index, `git.switch` with `create`) carries `op`, so that `undo` can
  name it.
- `move` of a directory works on file systems that refuse `RENAME_NOREPLACE`
  (NFS, FUSE such as sshfs); it failed there with `E_IO`. The description of
  the volume of a link that cannot be followed no longer fails, so `undo` of
  the creation of an absolute link on sshfs works.
- The copy of a read-only file (mode `0444`, such as the pack files of a git
  clone) into the trash no longer fails with `E_PERMISSION`, so `undo` of
  `git.clone` works.
- A change, an undo and a redo on a read-only volume or on a full volume fail
  with a message that says so (`the volume of ... is read-only`, `... is full`)
  and that no data was lost, instead of naming the temporary file of the
  operation.
- `undo` and `history` work on every volume. A change on a memory, network or
  removable volume, on a volume without a writable directory for the trash or
  without durable metadata (for example `/tmp` on `tmpfs`) keeps its previous
  content in the trash of the volume that holds the state directory of the
  account: the content is copied across the volumes, a created file is undone
  by removing it, and the result no longer reports
  `irreversible: trash_inactive` for it. A trash disabled by the
  configuration, a stopped space service and the space reserve still keep the
  previous content out of the trash.
- `undo` and `redo` restore a move across volumes: the source gets its content
  back from the trash and the destination returns to its state before the
  move. Before, the undo failed with `E_LOG_CONFLICT` for the source and then
  with `E_UNSUPPORTED`.
- The rollback of a new file on a volume without a trash removes the file
  instead of failing with `E_ROLLBACK_FAILED`, and `write`, `edit` and `patch`
  validate the new content before the first change, so a rejected write leaves
  the previous content untouched.
- The Go binding ships the current `NOTICE` of the repository, which names
  the undici bundle of the Node host; the lint job of `bindings-go.yml`
  compares the two files.
- Clippy passes on Windows: the test of the Node-API exports of
  `nurt.exe` reads the PE export table with a function that returns an error
  instead of calling `panic!` and `expect`.
- `cargo doc` with `-D warnings` passes again: the documentation of
  `nurt-node-bindings` names its private modules and functions as code spans
  instead of links that rustdoc cannot resolve.
- `cargo fmt --all --check` passes again for the crates `nurt-cli`,
  `nurt-js`, `nurt-napi`, `nurt-node-bindings` and `nurt-nodehost`.
- `guessHandleType` of the Node host returns the index of the handle type
  (`TCP`, `TTY`, `UDP`, `FILE`, `PIPE`, `UNKNOWN`) that the library of Node
  26.14.0 expects instead of its name, so `net.Socket({ fd })`, the standard
  streams and the IPC channel recognize the kind of a descriptor again.
- A pipe written as `run ["a"] |> run ["b"] input: stdin` runs again: the
  check that a correction keeps the meaning of a program counts the `run` that
  reads the previous `run` as a part of its pipe, as the binder does, and no
  longer refuses the program with `E_INTERNAL_CORRECTION`. The example of
  `project.check` writes the steps as words (`steps: [build, test]`), as the
  parameter takes them. The `fix` of `E_TYPE` for a list of values written as
  texts (`steps: ["build", "test"]`) writes every value of the list as a word,
  where it changed the first one only and gave a program that failed again.
- `sql` that creates a new database reports no `size_before` for it, where it
  reported a size of zero bytes for a file that did not exist.
- The message of `E_UNCORRECTABLE` for `tail -f` names no release: "Nurt has
  no command that follows a file", where it named release 0.1.7.
- The expiry review after a commit runs only when the review interval has
  passed since the last review. It ran after every commit, because every
  commit changes the operation index that the start of a program compares,
  and read every entry of every volume each time.
- A run whose only changes are below `run.preimage_exclude`, in a cache of a
  tool or in a path of a `.gitignore` file lists those changes in `changes`,
  where it listed none.
- The verdict of a `pytest` run counts the failed tests apart from the errors
  outside a test, such as an error of collection: `pytest: 2 failed, 1 error,
  0 warnings`, where it counted every failed test as an error. The record
  `diagnostics` has the field `failed` for it (the field `errors` is still the
  sum of both). The place of a failed test is the frame that raised the
  exception (`src/calc.py:2`), not the line of the call in the test file with
  the line number of another file.
- `git.diff` and `diff` in the text and Markdown views write the hunks as a
  unified difference that `git apply` and `patch` read (`--- a/path`,
  `+++ b/path`, `@@ -old +new @@ section`, the lines; `/dev/null` for an added or
  a deleted file; `Binary files a/path and b/path differ`), in a block marked
  `diff` in Markdown, without the identifier and the fingerprint of a hunk. The
  verbosity `detailed`, `fields` and the JSON view keep the records.
- `git.checkpoint` takes `label` with `action: compare`, `restore` and `delete`
  as the name of the checkpoint, instead of `checkpoint_id`: the label is
  resolved to the identifier. A label that no checkpoint has fails with
  `E_NOT_FOUND`, a label of several with `E_ARG` (`ambiguous_label`) that names
  them, and `label` with `checkpoint_id` with `E_INVALID_VALUE`. The example of
  the Git guide (`restore label: "before-refactoring"`) now works.

- `git.resolve` takes a list of files in `path`, which `take` applies to each in
  one operation (`hunks`, `hunk` and `content` still need one file). The
  `next_step` and `fix` of `git.resolve`, `git.stage` and the error of an index
  with conflicts name the files as absolute paths, as the language accepts
  them, no longer as paths relative to the repository, which `E_PATH_RELATIVE`
  refused. The examples of the pages of `git.resolve`, `git.merge` and
  `git.rebase` use absolute paths.

- `http.serve` reports the error of a handler in the record of the command:
  `last_error` holds the request or event, the code and the message of the last
  pipeline that failed, so that a `500` has a cause that can be read. The tests
  run the handler of the documentation through the real executor.

- The examples of the documentation are bound with `base`, and the examples of
  files run in a sandbox of their snapshot, in the tests of `nurt-core`
  (`doc_examples.rs`); the examples of `journal.*`, `log.*` and `trash.*` are
  left out.

- `http.download` takes `parents` (`true` by default, as `write`): the missing
  directories above `to` are created, each one a `create` entry of `changes`.
  With `parents: false` a missing directory fails with `E_NOT_FOUND` as before.

- `program.find` with `versions: true` asks a program that the index gives no
  version for: it runs `--version` (then `-V`) without a shell, with empty
  input, in an empty directory, with a limit of 2 seconds and under the
  refusals of `program.describe`, and returns the first version number of its
  output with `version_source: probe`.

- `ports` gives `pid` and `process` in every record: `null` for a socket whose
  owner the account may not read, the values for the sockets of its own
  processes. The note `source_unavailable` names the fix `privilege: elevated`.

- `firewall.allow`, `firewall.deny`, `firewall.remove` and `firewall.rules`
  report a refusal of the program for want of rights as `E_PRIVILEGE` with the
  fix `privilege: elevated` also when the program words it in the language of
  the account (`ufw` in Polish: the script needs administrative rights). A call with
  `preview: true` that cannot read the rules no longer fails: it returns the
  plan with the state before marked `unverified`, and starts no program that
  changes the firewall.

- `analyze.check` finds the project from the paths it is given: without `base`
  it uses the nearest ancestor of the first path that holds `pyproject.toml`,
  `Cargo.toml`, `package.json` or `.git`, no longer the working directory of
  the process, so `ruff`, `complexity` and `duplication` examine the files of
  the call. A path that does not exist fails with `E_NOT_FOUND`, a path that is
  in no project or outside the project directory with `E_INVALID_VALUE`. Every
  entry of `checks` has `files`, `skipped` and `message` (`checked 3 files` or
  `tool unavailable: <reason>`); a built-in check that examined no file has the
  status `skipped`, so the verdict is `incomplete`; the note `nothing_matched`
  is no longer given.

- `check_references: true` of `remove`, `rename` and `replace` looks for the
  importers of a module in the whole project: without `base` it searches below
  the nearest directory with a marker of a project (`.git`, `pyproject.toml`,
  `Cargo.toml`, `package.json`, `go.mod`, ...) above the first path. Before it
  searched only the directory of the path, so `from pkg.mathx import mul` in a
  file next to `pkg/` was not found.

- `disown` reports `job jN detached from its session` as the irreversible
  effect, not `priority of job jN`.
- A program that is not found is offered only the names that are close to it:
  one edit away for a name of up to 4 characters, one in 4 characters for a
  longer one, with the same first letter, and the `fix` is set only for a
  single best name one edit away. `nurt` was given `chrt`, `curl` and `cut`,
  and the first of them was the `fix`.
- `firewall.*` and the other administration commands run their programs with
  `LC_ALL=C`, so that the refusal of `ufw` in the language of the account
  (in Polish: the script needs administrative rights) is recognised as a missing
  privilege and not reported as a failed stage.
- The text view of `search` shows the whole line that holds each match, not
  the matched fragment alone.

- `if_match: @c.etag` works: `@name.field` of a named result that holds one
  record is the field, not a list of one value, so an etag, a path or a count
  read from a result is an argument as it is; `if_match` also takes the record
  itself (`if_match: @c`), `"{@c.etag}"` formats, and `@c.0.etag` reads an item
  of a list by its index, as the language reference says.
- A field that the kind of a record declares and one record lacks, such as the
  `extension` of a directory or of a file with no dot in its name, reads as
  `null` in `filter`, `sort`, `group`, `summarize by:` and `distinct`, and
  `E_UNKNOWN_FIELD` lists the declared fields. Before, a directory in the
  result made `filter extension == "py"` fail.
- The key of a map may be written with capitals: `env: {RUSTUP_TOOLCHAIN:
  "stable"}` no longer fails with `E_LEXICAL` and the advice to use lower
  case. A name with capitals elsewhere is still an error, and its message now
  shows the two ways out.
- `git.commit` signs through the program that `gpg.program` names, as git
  calls it (`gpg --status-fd=2 -bsau <key>`), and leaves the directory of GnuPG
  to `GNUPGHOME` and to the program. Before, Nurt gave `--homedir` of the
  account running Nurt and ended with `E_GIT_SIGN no_key` for a key that git
  signs with. A directory that Nurt names itself reaches an MSYS build of
  GnuPG, such as the one of Git for Windows, in the form `/c/dir`, which that
  build reads as an absolute path.
- The preview of an `undo` or `redo` names the conflicts that the undo itself
  would refuse with `E_LOG_CONFLICT` (`notable conflicts`, with the paths).

- The workflow `python-binding` installs the Rust toolchain with `rustup`, as
  `CI` does. The action `actions-rust-lang/setup-rust-toolchain` refers to
  `Swatinem/rust-cache`, which the actions policy of the enterprise did not
  allow, so every job of the workflow failed at its start; the workflow also
  runs when its own file changes.
- On macOS a program on the terminal of the user stops with Ctrl-Z and
  continues with `fg` or `bg`. The wait for the end of the program took the
  report of the stop for its end, because `waitid` of macOS returns a stop
  also when only ends are requested; the terminal of the program was closed
  and the hangup ended the stopped program.
- `jobs` with a list of identifiers returns one record for every job of the
  list, also for a job that ended before the call; such a job was left out of
  the result and the header did not count it as finished.
- The sequence file of the command log is replaced through a temporary file in
  the directory of the command log, not in the state directory. When
  `nurt.log` lies on another volume than the state directory, as
  `/var/lib/nurt.log` does on a server whose accounts keep their state on a
  data volume, the rename failed across volumes and every change was recorded
  as irreversible with `trash_error`.
- A file of a journal entry that the process may not read, such as a state
  file written by a process of the administrator, makes that entry damaged
  instead of stopping the journal, `undo`, `log.status` and
  `trash.purge` of the account.
- A process of the administrator refuses a state directory or a journal
  directory of another user, so it never writes files of its own into the
  journal of an account.
- The tests of the engine no longer depend on the place of the target directory
  of the build nor on the free space of its volume: the tests of calls,
  closures, control flow, signal handlers and the trace declare their
  temporary directory as the project, and the tests that undo or roll back a
  change set a reserve of 1 MiB, so that the journal stays active on a CI
  runner whose free space is below the default reserve of 15 % of the volume.
  The test of the protected paths expects the problem `home` for `/home` when
  the home directory of the account lies there. The golden bound trees carry
  the current revision of the catalog.
- The check of the repository content admits the Polish descriptions of the
  documentation pages of the website and the audience titles of its section
  pages; the overview page of the product names its card section without a
  generic heading.
- `[Environment]::OSVersion.Platform` of the PowerShell personality is `Unix`
  on macOS, as in PowerShell 7, instead of the Silverlight value `MacOSX`.
- `watch` does not report the creation of a watched path, which FSEvents
  on macOS may deliver for a directory created shortly before the watch
  starts.
- The tests run on macOS: names that differ only in case are replaced in the
  tests of globs and of the nearest name, the temporary directory is compared
  in canonical form (`/private/var`), the tests use `/usr/bin/true`, read the
  niceness with `ps`, write the user configuration to `Library/Application
  Support/Nurt` and expect `/home` to be a system directory where the homes
  lie in `/Users`.
- On macOS the stop of a program attached to the terminal (Ctrl-Z) is read
  from the process table (`proc_pidinfo`), because `waitid` did not report
  it there and the job never became stopped.
- The tests run on Windows: tests with POSIX paths give them the drive `C:`
  where the virtual file system needs it, the tests of the zones and of the
  protected Unix directories run on Unix and a test covers `C:/`,
  `C:/Windows` and `C:/Program Files`, the temporary directory is not
  canonicalized into the form `\\?\`, paths in program text are written
  with `/`, and the tests expect the line end `\r\n`, the directory
  `Scripts` of a virtual environment and the time resolution of 100 ns.
- The tests of the volumes of the journal expect the directory name of the
  journal of the host (`.nurt.noindex` on macOS) and the Unix layout only on
  Unix.
- The job Coverage of the CI frees the disk of the runner before the
  instrumented build, which ran out of space.
- The Python, .NET and Go bindings send the option `trace` of the request
  schema, and the Python types know the members `exit` and `trace` of the
  report; the schema conformance checks of the bindings failed without them.
- On Windows a short program on a captured pseudoconsole (`cmd /c echo`)
  keeps its output: the pseudoconsole is closed when its screen has been
  quiet for 200 ms, at most 2 s after the end of the program, instead of at
  once, which dropped the last screen.
- The test of the wait for a list of jobs waits up to 10 s instead of 300 ms
  for two jobs that take 50 ms; on a busy Windows runner the start of a
  program took longer than 300 ms, so one job was still running at the limit.
- The tests of `control_flow` write their files without the write bit of the
  group, because `import` refuses such a file and a host with the umask 002
  created them.
- The test of the native calls of `nurt-ext` is gated by two attributes, so
  that Clippy with `--all-features` treats its helpers as test code.
- CodeQL: `getifaddrs` writes its list pointer into an uninitialized
  location in `nurt-net`, the writer of the Go binding does not compute a
  capacity from the length of a message, and the name of a temporary file of
  Windows names its clock part instead of a nonce.
- Dependencies: `astro` 7.4.7 and a lock file with `undici` 8.14.1 and
  `zod` 4.6.7 for the website, `lodash` 4.18.0 in the install model of the
  benchmarks and `vitest` ^4.1.11 in the JSON corpus of the tests.
- The smoke test of the container images pulls an image that is not present
  before it runs it; the message of the pull reached the check of the version
  output, so the publication of the images of 0.1.7 failed.
- On Windows a program on a pseudoconsole no longer takes over the redirected
  standard handles of the process that starts it: the startup information
  gives it invalid handles, so its output reaches the screen of the
  pseudoconsole instead of the output of the parent.
- On macOS the suspend key (Ctrl-Z) stops the process group of the program
  when the terminal reports no foreground group: `tcgetpgrp` fails on the
  master side of a pseudoterminal there, so nothing was stopped.
- `rename` counts the groups of a pattern correctly when a character class
  starts with `]` or `[^]`; the first `]` is a member of the class.
- The `mypy` check of the Python binding accepts the lookup of a pending
  request by a string, and the Go binding carries the file `NOTICE` that its
  workflow compares with the one of the repository.
- The tests of waiting for jobs and of the progress lines no longer depend on
  the speed of the runner: the wait before the move to the background is 2 s,
  the clock of the wait for any finished job starts before the jobs, and the
  elapsed time of a progress line is normalised in the assertions.
- Dependencies: `wasmtime` 51.0.1, which fixes RUSTSEC-2026-0640 and the
  advisory of the stale exit frame pointer in `resource.drop`.
- The example of the module `record` of `nurt-contracts` builds again: it
  writes `kind`, `size` and `modified` of an `Entry` as optional values, as
  the fields are declared, so the documentation tests of the workspace pass.
- The interface list of the `os` module of the Node binding is read with a
  single uninitialised slot for the head and walked with `as_ref`, as the
  interface lists of `nurt-net` are, so no raw pointer is dereferenced in the
  walk.
- `ConvertFrom-SecureString` takes the initialization vector of a sealed text
  from the random source of the operating system. It took it from the shared
  generator of the cmdlets, which `Get-Random -SetSeed` makes repeatable; that
  generator is now used only when the system source fails.
- `nurt-cmd` builds on Windows on its own: its manifest enables the
  `Win32_UI_WindowsAndMessaging` feature of `windows-sys`, which
  `ShellExecuteW` needs. In a build of the whole workspace another crate
  enabled the feature, so the missing feature showed only in a build of the
  crate alone.
- The correction of escapes reads a text literal as the binding reads it: for
  a parameter of the type `text | path`, such as `stdin` of `run` and `send`
  of `net.tcp`, the literal is a text and keeps its control escapes. On
  Windows the correction read `"PING\r\n"` as a path, and the program failed
  with `E_INTERNAL_CORRECTION` because the corrected program bound the
  literal to a text.
- `http.download` and `http.request` resolve the paths of `to`, `save` and
  `body` as the file commands resolve a path: a path that is not absolute,
  on Windows also `/home/user/a.txt` without a drive, is taken below the
  base directory of the request. The static check keeps the path as written,
  so a program with such a path no longer fails before it runs.
- The scope of `analyze.check` and of the other analysis commands reads a
  path from the root as a place outside or inside the project on every
  system. On Windows `/srv/other/b.py` has no drive and is not absolute, so
  it was read as a directory `srv` of the project, and `analyze.check`
  accepted it instead of failing with `E_INVALID_VALUE`.
- The partitioned test run of the CI fails when a partition runs no test
  (`--no-tests=fail`), as the run of the whole workspace did before the
  tests were compiled into an archive; the test of the workflows reads the
  command continued on the next line whole.
- `packaging/ci/release.yml`, the source of the release workflow, carries the
  comment on the install name of the shared library and the version of its
  installed copy again, so the test of the workflow copies passes.
- The step `shell-scripts` of `tools/release/full-check.sh` checks the shell
  scripts that the hygiene workflow checks: the frozen copies under
  `tests/corpus/scripts` are left out, as in the workflow.
- `undo` of a move across volumes over an existing file gives the source its
  moved content and the destination the content that the move replaced. The
  restore looks up the record of each address by its role, so the preserved
  content of the destination no longer lands in the source.
- The report of `run` names the entry of the trash that holds its changes in
  the field `op` of the record `exec`, so that `undo` with this number
  reverts the changes of a run that watched directories.
- `run` with `watch` skips the trash directories of the product
  (`nurt.trash`, `.nurt` and the other names of a journal) when it scans and
  when it reads events, so a run on a watched volume records only its own
  changes and not the entries that its own trash writes.
- `undo` of a block `steps` or of several entries that changed the same file
  restores the file once, from before the oldest change, and checks it once
  against the state after the newest one, and no longer fails with
  `E_STALE` because the path was restored twice in one transaction. The
  older changes are marked undone with it.
- `redo` of an `undo` of a move over an existing file on a volume without a
  trash of its own (`/tmp`, `/dev/shm`) moves the file again instead of
  failing with `E_EXISTS`: the restore declares the destination as replaced
  when an earlier step of the same transaction removes it.
- When two processes undo the same entry at the same time, the later one
  answers that nothing is left to undo (or reports the conflict of the new
  state) instead of failing with `E_STALE`: `undo` and `redo` plan once more
  from the journal after a transaction found the files changed since the plan.
- `undo` and `redo` report as a conflict the entries that another program put
  into a directory which the operation created, instead of removing the
  directory with them; `on_conflict: force` removes them into the undo entry,
  where `redo` brings them back. A link that another program replaced by a link
  with a target of another length counts as changed as well.
- `redo` of a move over a file across volumes gives the destination the
  permission bits recorded with the moved content. When the metadata could not
  be carried to the staged file and the content is copied into the existing
  file, the recorded metadata is applied to that file after the copy, so the
  destination no longer keeps the bits of the file it replaced.

## [0.1.7] - 2026-12-04

### Added

- The page `node` of the documentation lists the state of every module of
  the Node library in this release, and the script
  `tools/node-tests/run_node_tests.py` runs the selected tests of Node.js
  with `nurt node` and writes `tests/node/status.toml`.
- The tool `nurt-js-test262` runs the conformance suite test262 on the
  JavaScript engine of Nurt: the directories `language`, `built-ins`,
  `annexB` and `harness`, strict, sloppy and module forms, negative and
  asynchronous tests, `$262` and a time limit per test, in parallel, with
  the baseline file `tests/js/test262-baseline.toml` that guards the count
  of passed tests.
- The `node` personality has the binding `http_parser`, an incremental
  HTTP/1.1 parser for requests and responses with `Content-Length`,
  chunked and read-to-end bodies, keep-alive and upgrades, so `http` clients and
  `http.createServer` work over the TCP handles.
- The `node` personality has the binding `zlib`: deflate, inflate, raw
  deflate, gzip with concatenated members, gunzip and unzip in streams and
  synchronous calls, `crc32`, `crc32c` and the constants of `zlib`.
- The `node` personality has the stream bindings `stream_wrap`,
  `tty_wrap`, `pipe_wrap` and `tcp_wrap`, so `process.stdout`,
  `process.stdin`, `tty`, `net` sockets and servers work, the bindings
  `process_wrap` and `spawn_sync` behind `child_process` (`spawn`, `exec`,
  `spawnSync`, `execSync`; `node` starts this executable, missing shells
  start the compatibility interpreters of Nurt), `cares_wrap` for
  `dns.lookup`.
  Reads run on a thread per stream, writes complete synchronously.
- The `node` personality has the internal binding `crypto`: `createHash`,
  `crypto.hash` and `createHmac` with MD5, SHA-1 and the SHA-2 family,
  `pbkdf2`, `randomBytes`, `randomFill`, `randomUUID`, `getRandomValues`,
  `timingSafeEqual`, `createSecretKey` and the classes `KeyObject` and
  `CryptoKey`.
- The `node` personality has the internal bindings `buffer`,
  `string_decoder`, `url`, `url_pattern`, `encoding_binding` and `os` that
  the bootstrap of Node.js loads: the encodings, search, comparison, fill
  and copy of `Buffer`, `atob` and `btoa`, streaming decoding of
  `StringDecoder`, WHATWG URL parsing with the component offsets of Ada,
  URL setters, `url.format`, `domainToASCII`, `pathToFileURL`, UTF-8 of
  `TextEncoder` and `TextDecoder`, and the system information of the module
  `os`. `URLPattern` throws `ERR_METHOD_NOT_IMPLEMENTED`;
  `os.networkInterfaces()` is empty on Windows.
- The `npm` and `npx` personalities install and run packages of the npm
  registry without Node.js: `install` (with `-D`, `-O`, `-E`, `--no-save`,
  `-g`), `ci`, `uninstall`, `update`, `run`, `test`, `start`, `exec` and
  `npx`, `init`, `view`, `config`, `pack`, `version`, `ls`, `outdated`,
  `audit`, `prune`, `root`, `bin` and `prefix`. The tree is resolved with
  hoisting into `package-lock.json` version 3, tarballs are checked against
  their integrity and cached, executables are linked into `node_modules/.bin`
  (shims `.cmd` and `.ps1` on Windows), lifecycle scripts run with the
  variables of npm and with `node` on `PATH` when no Node.js is installed;
  `.npmrc`, scoped registries and tokens are read. `install`, `ci`,
  `uninstall`, `update` and `prune` of a project run as one program `run` of
  Nurt with the project folder watched, so their changes are one operation of
  the journal, unless `NURT_NPM_JOURNAL=off`, and `nurt undo` restores the
  files the command changed, such as `package.json` and `package-lock.json`.
- `List[T].ConvertAll` of the PowerShell interpreter returns a list of the
  converted items.
- The group `defender` manages Microsoft Defender through the provider
  `root\Microsoft\Windows\Defender` of WMI, without the PowerShell module:
  `defender.status` reads the state, the settings, the threats and the
  detections, `defender.scan` runs a quick, full or custom scan,
  `defender.update` updates the signatures and `defender.exclusion` adds or
  removes an excluded path, extension or process, which `undo` reverses.
- An index written right after a value, `@xs[0]` or `@m.items[-1]`, is the
  call `at(list, index)`: the item at a position counted from 0, from the end
  when negative.
- The function `tz()` gives the IANA name of the time zone of the
  evaluation, `"UTC"` unless the environment names another.
- The corrections of bash translate `${10}` and the higher braced positional
  parameters of a script like `$1` to `$9`, and refuse `${PIPESTATUS[n]}`
  and `$PIPESTATUS` with a hint to the field `pipe_status` of the result of
  `run`.
- The corrections of PowerShell translate the compound assignments
  `$x += v`, `-=`, `*=`, `/=` and `%=` into `let x = evaluate @x + v` and the
  other operators, `-like` and `-notlike` into an anchored pattern that
  ignores case, and `-split` before its operand into
  `split(trim(@text), /\s+/)`.
- The `cmd` personality runs batch files and command lines without
  `cmd.exe`: `nurt cmd`, the names `cmd` and `cmd.exe`, the switches of
  `cmd.exe` up to `/C` and `/K` with its quote rule, and the interactive
  session. `for` runs in all its forms (`/d`, `/r`, `/l`, `/f` over files,
  texts and the output of a command) with the `%~` modifiers of its variable.
  The file commands `dir`, `type`, `copy`, `move`, `del`, `erase`, `ren`,
  `rename`, `md`, `mkdir`, `rd`, `rmdir`, `mklink`, `cd`, `pushd` and `popd`
  are internal; their changes go through the journal, so `nurt undo` reverses
  them, unless `NURT_CMD_JOURNAL=off`. The page `docs/site/cmd.md` describes
  the personality, and the tests of `nurt-cmd` run the corpus of batch files,
  the command lines of npm, Rust, Python, MSBuild and `vcvarsall.bat`, and the
  arguments that batch files receive.
- The crate `nurt-ps-bcl` emulates the network, cryptography, XML and process
  types that PowerShell scripts use: `System.Net.WebClient`,
  `System.Net.Http.HttpClient` with its messages and content, `Dns`,
  `IPAddress`, `WebUtility`, `HttpUtility`, `ServicePointManager`, `TcpClient`
  and `Ping`; `System.Security.Cryptography` hashes, HMAC,
  `RandomNumberGenerator`, `Rfc2898DeriveBytes`, `Aes` (ECB and CBC), `AesGcm`
  and `X509Certificate2`; `System.Xml.XmlDocument` with XPath 1.0 and the `[xml]`
  cast; and `System.Diagnostics.Process`, `ProcessStartInfo` and `Stopwatch`.
  Requests, name resolution, ping and processes run as the commands
  `http.request`, `http.download`, `network.resolve`, `network.ping`, `run` and
  `jobs` through the system gateway, so zones and consent apply as to the
  cmdlets.
- Node.js programs: the crate `nurt-js` (a JavaScript engine interface with a
  QuickJS-ng backend), the crate `nurt-node-bindings` (event loop on `mio`,
  thread pool, `process.nextTick`, the bindings `timers`, `process_methods` and
  `uv`, the errors of libuv and the `ERR_*` errors of Node) and the crate
  `nurt-nodehost` (the entry point of the `node` personality with the options
  of the command line, `process`, `console`, timers, the exit codes of Node and
  the events `beforeExit` and `exit`). The page `docs/site/node.md` documents
  the execution, the version, the exit codes and the loop.

- Node.js programs: the bootstrap bindings of `nurt-node-bindings` that the
  vendored `lib/` of Node reads and no other binding owns: `async_context_frame`,
  `async_wrap`, `blob`, `config`, `constants`, `contextify`, `credentials`,
  `diagnostics_channel`, `errors`, `icu` (a subset: string width, transcoding and
  the converters of `TextDecoder` for UTF-8, UTF-16LE and Latin-1),
  `inspector` (as in Node built without the inspector), `messaging`
  (`structuredClone` and `DOMException`, no message ports), `mksnapshot`,
  `module_wrap` (constants and loader callbacks), `modules` (the reader of
  `package.json`), `options` (the table of command line options), `performance`,
  `permission`, `profiler`, `sea`, `signal_wrap`, `symbols`, `task_queue`,
  `trace_events`, `types`, `util`, `wasm_web_api` and `worker`. `vm` contexts,
  `worker_threads`, message ports and histograms report
  `ERR_METHOD_NOT_IMPLEMENTED`.

- The `fs`, `fs_dir` and `fs_event_wrap` bindings of the Node layer
  (`nurt-node-bindings`): the interface of `internalBinding('fs')` of Node v26
  (descriptors, `stat` arrays, `readdir`, `mkdir`, `rename`, `copyFile`,
  `symlink`, `cp`, `FSReqCallback`, `FileHandle`, `kUsePromises`,
  `StatWatcher`), `opendir` and `fs.watch` through `notify`. Changes of files
  go through `nurt-fs`; with `NURT_NODE_UNDO=on` each call is one journal
  entry that `nurt undo` reverts. The default is off.

- The crate `nurt-ps` is the entry point of the `pwsh` and `powershell.exe`
  personality: `nurt_ps::run(Invocation) -> i32`. It reads the options
  `-Command`, `-File`, `-EncodedCommand`, `-NoProfile`, `-NoLogo`,
  `-NonInteractive`, `-NoExit`, `-ExecutionPolicy` (accepted and ignored),
  `-WorkingDirectory`, `-InputFormat`, `-OutputFormat`, `-Version` and `-?`,
  assembles the session of the PowerShell 7 interpreter from its crates, reads
  the profile of an interactive session, runs an interactive loop on
  `reedline`, and writes and reads CLIXML for `-OutputFormat xml` and
  `-InputFormat xml`. Exit codes: 0 success, 1 terminating error or failed
  last statement of `-Command`, N for `exit N`, 64 an error of the command
  line.
- `Copy-Item -ToSession` and `-FromSession`, and the paths of the drive `IIS:`
  in `Get-Item`, `Get-ChildItem` and `Set-ItemProperty`, reach the
  administration cmdlets of `nurt-ps-cmdlets`.
- The bash corpus `tests/d1/correction/bash/mistakes.jsonl` has cases of the
  translations of `sed` as a stage over lines (`B16`, `B17`) and of
  `find -type f -empty` (`B14`): `bash-b14-06`, `bash-b16-05`, `bash-b16-06`,
  `bash-b17-08` and `bash-b17-09`.
- `du -h DIR` without `-s` is translated (`B37`) to `list "DIR" depth: 1 type:
  directory view: sizes`: the subdirectories of the first level, each with the
  total size of its contents. `du -h` without a directory still runs as the
  program (`B61`).


- Node.js programs: the crate `nurt-js` (a JavaScript engine interface with a
  QuickJS-ng backend), the crate `nurt-node-bindings` (event loop on `mio`,
  thread pool, `process.nextTick`, the bindings `timers`, `process_methods` and
  `uv`, the errors of libuv and the `ERR_*` errors of Node) and the crate
  `nurt-nodehost` (the entry point of the `node` personality with the options
  of the command line, `process`, `console`, timers, the exit codes of Node and
  the events `beforeExit` and `exit`). The page `docs/site/node.md` documents
  the execution, the version, the exit codes and the loop.

- The crate `nurt-node-resolve`: `package.json` reading with a cache, the CommonJS `require.resolve` and the ES module `ESM_RESOLVE` algorithms of Node.js (`exports`, `imports`, conditions, self-reference, built-in modules, `file:` URLs on POSIX and Windows paths) with the error codes and messages of Node.js.
- An interpreter of the PowerShell 7.5 language runs `.ps1` scripts, modules
  and `pwsh -Command`, `-File` and `-EncodedCommand` calls without PowerShell
  and without .NET on Linux, macOS and Windows; the executable selects it
  under the names `pwsh`, `powershell` and `pwsh-preview` and as `nurt pwsh`.
  File, process and service cmdlets run through the engine, so `nurt undo`
  reverts the changes of a script and `-WhatIf` is a preview. The interpreter
  emulates the frequently used .NET types, the COM classes `WScript.Shell`,
  `Scripting.FileSystemObject` and `Shell.Application` on Windows, modules
  with manifests and a subset of Pester; the administration modules
  (`ScheduledTasks`, `NetSecurity`, `Storage`, `ActiveDirectory`, `Hyper-V`,
  IIS and others) call the native Nurt commands. Unsupported .NET types,
  binary modules, `Add-Type` with source code and the WSMan remoting protocol
  end with `E_DOTNET_UNAVAILABLE`, `E_BINARY_MODULE`,
  `E_ADD_TYPE_UNSUPPORTED` and `E_PSRP_UNSUPPORTED`.
- The commands `net.tcp` and `net.udp` exchange bytes over a TCP connection or
  a UDP datagram without a shell: as a client they connect (address), write
  `send` and read the answer, with `listen: true` they wait for one connection
  (datagram), read the request and answer it. Every wait ends at `timeout`, the
  answer is cut at `max_bytes`, and the result is one `map` record with the
  addresses, the sizes and the data. The group `network` has 7 commands and the
  catalog 197; the commands replace `/dev/tcp` and `/dev/udp` of bash and
  `System.Net.Sockets.TcpClient` of PowerShell.
- The output of a program as a value, `$(…)` of a shell: a pipeline in
  parentheses where an argument takes a text or a path is the value of that
  argument (`run ["git", "tag", "v1", (run ["git", "rev-parse", "HEAD"])]`,
  `lines (run ["git", "rev-parse", "--show-toplevel"])`,
  `format("{}/bin", (run […]))`). The value of a `run` is its standard output
  without the line breaks at its end, as one word that is never split; a
  program that ends with a code other than 0 fails the substitution with
  `E_STAGE_FAILED` before the outer stage starts. A pipeline that changes files
  is refused when the program is bound. Golden files to refresh: `nurt-bind`
  (`bind_golden`), `nurt-syntax` (`hash_golden`), `nurt-contracts` (BLESS).
- `run` connects programs without a shell: `run ["a"] |> run ["b"] input:
  stdin` (or `run [["a"], ["b"]]`) passes the standard output of each program
  to the standard input of the next one while all of them run, through
  channels of a few chunks, so a slow reader stops the writer, no file holds
  the stream and its size has no limit. The result is one `exec` with `stages`
  (command, exit code, status, time and bytes of every program) and
  `pipe_status` (the statuses as `PIPESTATUS` reports them); `pipefail: true`
  takes the exit code of the last program that failed. The new record object
  `PipeStage` and the fields `stages` and `pipe_status` of `exec` change the
  schema `nurt-value-1`.
- `run` redirects output without a shell: `stdout:`, `stderr:` (also `stderr:
  stdout`), `mode: create|overwrite|append` and `tee: [...]` write the output to
  files while it flows on; the files are changes of the run, so their previous
  content is kept and `undo` restores it. `stdin_file:` is the input from a
  file and `input: stdin` writes the input records, one line each, to the
  standard input of the program instead of passing them as arguments.
- `run line: "git log | grep fix | wc -l"` writes programs, pipes and
  redirections as one text that Nurt reads and no shell runs: words split at
  white space, `'…'` and `"…"` quote, `|` separates programs, `>`, `>>`, `2>`,
  `2>&1` and `<` redirect the whole pipe, and a character that a shell would
  expand (`$`, `` ` ``, `;`, `&`, `(`, `)`, `*`, `?`, `[`, `]`, `{`, `}`, `~`,
  `#`) is `E_INVALID_VALUE` unless quoted with `'…'`. The translation of bash
  writes a pipe of programs in the shortest of three forms: the line, the list
  of lists and the chain; for `producer --all | filter -x | consumer -n 5` they
  take 54, 70 and 106 characters against 42 in a shell. `command` is no longer
  required by the catalog; a call without `command` and `line` is still
  `E_MISSING_PARAM`. Golden files to refresh: `nurt-bind` (`bind_golden`),
  `nurt-tooldef`, `nurt-docgen --test repository`, `nurt-correct` (corpus).
- `run` has `>(...)` and `coproc` of a shell. `as_sink: {log: ["gzip", "-c"]}`
  gives the program the path of a temporary file where `<log>` stands, and after
  the program ended the sink reads the file as its standard input (a map with
  `command` and `stdout` writes the output of the sink to a file that `undo`
  restores); the sink starts after the program, which is the difference from a
  shell that streams. `coproc: "calc"` keeps a program running between calls of
  one process: `run ["bc", "-l"] coproc: "calc" send: "1/3" receive: 1`, then
  `until: /pattern/` to read up to a line and `close: true` to end it; the
  result is one `map` record with `lines`, `timed_out` and `exit_code`, and the
  output kinds of `run` now include `map`. Golden files to refresh: `nurt-bind`
  (`bind_golden`), `nurt-tooldef`, `nurt-docgen --test repository`.
- `run` gives a program files as descriptors above 2, `3>file`, `3>>file`,
  `3<file` and `3<>file` of a shell: `fds: {"3": ">status.log", "4":
  "<key.bin"}`. The files are opened before the program starts (`E_SPAWN` when
  one cannot be opened), a file that is written is a change of the run that
  `undo` restores, and a descriptor that is not given is closed in the program.
  On Linux and macOS the descriptors are copied with `dup2` between `fork` and
  `exec`; on Windows they go through the handle list of `STARTUPINFOEX`
  (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`) and the table of inherited descriptors
  of the C runtime, which only programs built with that runtime read. Golden
  files to refresh: `nurt-bind` (`bind_golden`), `nurt-tooldef`,
  `nurt-docgen --test repository`.
- `run` has the process substitution of a shell: `as_file: {a: ["sort",
  "x.txt"]}` runs the program first, writes its standard output to a
  temporary file and replaces `<a>` in the arguments with the path of the
  file; the files are removed when the run ends.
- `lines`, `parse` and `split` may follow `run`; `lines` reads the file of the
  standard output of the run (`exec.stdout_file`), so `run [...] |> lines |>
  first 5` gives the output of a program as records. The catalog entry of `run`
  takes the input kind `any`.
- The translation of bash writes pipes between programs as `run ... |> run ...
  input: stdin`, a command of Nurt after a program as `run ... |> lines |> ...`,
  and `>`, `>>`, `&>`, `2>`, `2>>`, `<` and `tee` on a program as the
  parameters `stdout`, `stderr`, `mode`, `tee` and `stdin_file` of `run`; a
  here-document given to a program (`PROGRAM <<EOF`) becomes its `stdin`.
- The guides for bash and PowerShell list the forms of pipes, `2>&1`, `>`,
  `>>`, `2>`, `&>`, `<`, `tee` and `$(…)` that `run` replaces.
- The translation of bash writes the streams of a shell without one: a process
  substitution `<(…)` and `>(…)` as `as_file` and `as_sink` of `run`, a file
  on a descriptor above 2 (`3>F`, `3>>F`, `3<F`, `3<>F`) as `fds`,
  `exec 3<>/dev/tcp/HOST/PORT` with the text written to descriptor 3 and read
  from it as one `net.tcp` (`/dev/udp/` as `net.udp`), and `coproc cmd` with
  the lines written to `${COPROC[1]}` as `run … coproc:` with `send:`. The
  translation of PowerShell writes `Tee-Object F` after a program as `tee:`,
  `2>&1` and `*>&1` as `merge_stderr: true`, `>`, `>>`, `2>` and `*>` after a
  program as `stdout:` and `stderr:`, `Start-Process -RedirectStandardOutput`,
  `-RedirectStandardError` and `-RedirectStandardInput` as `stdout:`, `stderr:`
  and `stdin_file:`, and `New-Object …TcpClient(host, port)` as `net.tcp`.
  Golden files to refresh: `nurt-correct` (corpus and `corr_rev` of the
  tables).
- Bash translation: `${v:=x}` becomes `let v = evaluate default(@v, "x")`
  before the command that reads `@v`, `: ${v:=x}` and `: $((i += 1))` are
  only the `let`, an assignment inside `$(( ))` (`=`, `+=`, `-=`, `*=`, `/=`,
  `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=`, `**=`, `++i`, `i++`, `--i`, `i--`)
  binds the new value first, and `$SECONDS` is `to_int(elapsed() / 1s)` in
  values, arithmetic and conditions; `$?` is `exit_code` in a condition.
- `disks` takes an optional path (`disks "/home/user"`) and lists only the
  volume that contains it, the one with the longest mount point; the path must
  be absolute and must exist. `df -h PATH` is translated to it (`B35`).
- Node.js programs: the crate `nurt-js` (a JavaScript engine interface with a
  QuickJS-ng backend), the crate `nurt-node-bindings` (event loop on `mio`,
  thread pool, `process.nextTick`, the bindings `timers`, `process_methods` and
  `uv`, the errors of libuv and the `ERR_*` errors of Node) and the crate
  `nurt-nodehost` (the entry point of the `node` personality with the options
  of the command line, `process`, `console`, timers, the exit codes of Node and
  the events `beforeExit` and `exit`). The page `docs/site/node.md` documents
  the execution, the version, the exit codes and the loop.

- The crate `nurt-node-resolve`: `package.json` reading with a cache, the CommonJS `require.resolve` and the ES module `ESM_RESOLVE` algorithms of Node.js (`exports`, `imports`, conditions, self-reference, built-in modules, `file:` URLs on POSIX and Windows paths) with the error codes and messages of Node.js.
- `New-Item -ItemType SymbolicLink|Junction -Path L -Value T` becomes
  `create "L" type: link target: "T"` (`P09`); before, the `-Value` of a link
  was written into a file. `Wait-Process -Name N` ends with the fix `while
  (processes name: "N" |> count) > 0 limit: 1h { sleep 1s }`;
  `Get-Content -Wait`, `ForEach-Object -Parallel` (the form `each … parallel:
  N`) and `Set-Acl` end with errors that name the Nurt form of each system.
- `tr` after a command that gives lines is a stage (`B63`): `tr -d '\r'` is
  `replace /[\r]/ ""`, `tr -s ' '` is `replace / +/ " "` and `tr : ,` is
  `replace /:/ ","`. The change of case `tr a-z A-Z` (also
  `'[:lower:]' '[:upper:]'`) is `select text: upper(text)` and `tr A-Z a-z` is
  `select text: lower(text)`; the report names the assumption `case_unicode`,
  because `upper` and `lower` also change letters outside `a-z`. Another range
  in the second list, `-c` and a newline have no translation and run as the
  program (`B61`).
- `sed` after a command that gives lines is a stage (`B16`, `B17`): `cat F |
  sed 's/a/b/g'` is `lines "F" |> replace /a/ "b"`, `sed -n '2,4p'` is
  `filter no >= 2 and no <= 4`, `sed '/re/d'` is `filter text !~ /re/`.
  `find DIR -type f -empty` is `find "DIR" type: file |> filter size == 0`;
  `-empty` without `-type f` runs as the program (`B61`).
- `Tee-Object -FilePath F [-Append]` at the end of a pipeline becomes
  `write "F"` (`mode: overwrite` or `append`), as `Out-File` does; in the
  middle of a pipeline, or with `-Variable`, it ends with `E_UNCORRECTABLE`,
  because `write` passes nothing on.
- The fallback to the program (`B61`) also covers a form with a missing or an
  extra operand (`du -h`, `date +%F`) and a `find` predicate that Nurt has no
  counterpart of (`find . -type f -perm 600`): the program runs as
  written, without a shell, when the system has it.
- A line that starts with the name of a program of the system runs the program
  without a shell and without `run`: `make test -j4` is
  `run ["make", "test", "-j4"]`. The name is looked up in `PATH` (on Windows
  with the extensions of `PATHEXT`) when it is not the name of a command, a
  spelling variant or synonym of one, or a habit of another shell that the
  tables translate. The words keep the quoting of the shell and are never
  split, expanded or matched against file names; `cwd:` and the other
  arguments of `run` may follow them. The prefix `^` forces the program when
  Nurt has a command of that name (`^sort -u`). The report names the
  correction `B60`. The precedence is in `spec/grammar.md`, section 8.
- A command of the bash table with a flag that has no equivalent in Nurt no
  longer ends with `E_UNCORRECTABLE` when the system has the program: the
  program runs as written, without a shell (`run ["grep", "--null-data", …]`).
  The report names the correction `B61` and the assumption `fallback: run:
  external program, not translated`. The error stays when the program is not
  in `PATH`, when the command is a stage after `|`, and for an unquoted
  pattern.
- The bash table knows 81 more programs. 72 of them run as written, without a
  shell and without a working directory of their own (`B62`): `tee`,
  `seq`, `ssh`, `scp`, `rsync`, `jq`, `yq`, `make`, `cmake`, `npm`,
  `npx`, `pnpm`, `yarn`, `node`, `python`, `pip`, `cargo`, `go`, `dotnet`,
  `java`, `mvn`, `gradle`, `docker`, `kubectl`, `gh`, the text, system and
  network utilities of the list in `docs/guides/bash-migration.md`; `nurt
  migrate` translates them without a lookup in `PATH`. `ping -c`, `dig`,
  `nslookup`, `journalctl -u -n`, and the compression programs `zstd`, `xz`
  and `bzip2` are replaced by `network.ping`, `network.resolve`, `logs`,
  `compress` and `decompress` (`B63`); a form that the translation does not
  have runs as the program when the system has it (`B61`).
- `cut -d C -f LIST` is translated to `split` and `select` (`B63`): `cut -d:
  -f1,3 /etc/passwd` becomes `lines "/etc/passwd" |> split ":" names: ["f1",
  "f2", "f3"] |> select cells.f1 cells.f3`. A list of columns is numbers, commas
  and closed ranges; `-c`, `-b`, `-s`, an open range and a delimiter of more
  than one character run as the program when the system has it (`B61`).
- The PowerShell table translates the scheduled tasks to the commands of
  `schedule` (`P41`): `Start-ScheduledTask`, `Unregister-ScheduledTask`,
  `Disable-ScheduledTask` and `Enable-ScheduledTask` become `schedule.run`,
  `schedule.remove`, `schedule.pause` and `schedule.resume`, and `schtasks`
  with `/delete`, `/run`, `/change /enable|/disable`, `/query` and `/create`
  with a daily, hourly or minute schedule becomes the same commands or
  `schedule.create`. `Start-ScheduledTask` no longer ends with an error that
  advises `schtasks.exe`.
- `ForEach-Object { $_ -replace 'a', 'b' }` over the lines of `Get-Content`
  becomes `replace /a/i "b"` (`-creplace` keeps the case).
- `head`, `tail` and `grep` after a program become the parameters of `run`
  (`B24`): `make test | tail -20` is `run ["make", "test"] tail: 20`, `… |
  head -n 5` is `head: 5` and `… | grep -i web` is `filter: /web/i`. Other
  forms (`tail -f`, `tail -n +5`, `grep -v`, a file operand) stay errors.
- `xargs -n N -P M CMD` after a command that lists files becomes
  `… |> run [CMD] batch: N parallel: M`; without `-n` the report states the
  assumption that `run` starts one process per record.
- A number written without a unit where a `size` or a `duration` belongs is
  `E_TYPE` with the program in `fix`: `sleep 5` gives `sleep 5s` and
  `size: 3000` gives `size: 3kb`. A value that is the whole line (`5`,
  `"text"`, `10mb`, `true`) gives the `fix` `evaluate` before it.

- The commands `environment.set` and `environment.unset` change the persistent
  variables of the account (`scope: user`, the default) and of the machine
  (`scope: machine`): a registry value of Windows (`HKCU\Environment`,
  `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment`, with
  `expand: true` for `REG_EXPAND_SZ` and the announcement `WM_SETTINGCHANGE`),
  a line of `~/.profile` or of `/etc/environment` on Linux and of `~/.zshenv`
  on macOS. Each change is one target of the journal, so `undo` restores it.
  The catalog has 195 commands.
- The packages register the names `sh`, `bash`, `pwsh`, `powershell`, `node`,
  `npm` and `npx` (and `cmd` on Windows) for the executable without taking the
  place of a real program. `.deb` and `.rpm` hold links to `nurt` in
  `/usr/lib/nurt/compat/bin` and run `nurt-compat register` after installation:
  a name managed with `update-alternatives` or `alternatives` becomes an
  alternative with priority 10, an absent name becomes a link, a real program
  stays; the removal of the package removes the registration. The Homebrew
  formula installs the links in `libexec/compat` and names the directory in its
  caveats. Scoop, Chocolatey and `install.ps1` run `nurt-compat.ps1`, which makes
  the names in the folder `compat` at the end of `PATH`
  (`NURT_NO_COMPAT=1` skips it in `install.ps1`). The archives hold the script
  `nurt-compat` (Unix) or `nurt-compat.ps1` (Windows).
- `tools/release/full-check.sh` runs the full check of a release branch: the
  checks of continuous integration (format, patterns refreshed with no
  difference, clippy, build, tests, doctests, differential tests, `cargo doc`,
  `cargo deny`, advisories), of the hygiene workflow (content, style, headers,
  commits, ShellCheck, actionlint), of the release scripts and, new, of the
  workflows of the bindings that run only after a merge into `main` (the
  generated types, tests, `mypy` and `ruff` of Python, and the Node.js, Go,
  .NET and Java bindings), with a log per step, a summary and an exit code.
  The step `generated-files` fails when a `--check` option of a generator is
  not covered by a step. A release is merged into `main` only after the full
  check is green (`docs/conventions/branches-and-releases.md`). The release
  0.1.5 was merged with an outdated `bindings/python/src/nurt/types.py` that
  the workflow `python-binding` found on `main`.
- The test `packaging/tests/test_windows_resources.py` finds every Windows
  resource template of the repository (`*.rc.in`, `*.rc` and any file with a
  `VERSIONINFO` statement) and requires `FileDescription` and `ProductName` to
  be "Danaco Nurt" and `CompanyName` to be "Danaco Holding Group Sp. z o.o.".
  The file description of the setup wizard and of `nurt.exe` was "Danaco Nurt
  setup" and "Danaco Nurt command shell" in 0.1.5; the test fails when such a
  value returns. The release workflow and `tools/release/full-check.sh` run it
  with the other packaging tests.
- `nurt` as a shell: the options `-c <program>`, `-l`, `--login`, `-i`, `-` and
  groups such as `-lc`, and the names under which the executable is started
  (`-nurt` for a login shell, `sh`, `bash`, `dash` and `ash` for the stand-in of
  the shell of the system). `nurt -c` runs a line that `sshd`, `scp`, `rsync`,
  `git`, `make` or `npm` send to a shell: a protocol command (`git-upload-pack`,
  `scp -t`, `rsync --server`, `sftp-server`) with the standard streams of the
  shell, a program of the language or text in bash notation through the
  correction, a simple command without a shell, and other shell text with the
  error `E_SHCOMPAT_PENDING` until the compatibility interpreter is connected.
  An existing file with the extension `.nurt` as the first argument runs as a
  file, so `#!/usr/bin/env nurt` works. The packages `.deb` and `.rpm` list
  `/usr/bin/nurt` in `/etc/shells`; the script
  `packaging/tests/login-shell-scenarios.sh` holds the scenarios of the
  acceptance check on Debian 13.
- The interactive session as the daily shell: the startup files `profile.nurt`
  and `init.nurt` of the system and of the account (read only when the owner
  and the permissions allow it), `alias` and `unalias`, functions that stay for
  the session, `prompt` with a format (`{dir}`, `{git}`, `{code}`, `{time}`,
  `{user}`, `{host}`, colours) and the key `session.prompt`, the edit modes
  `emacs` and `vi` with `bind`, statements of many lines, `Alt-e`, the history
  references `!!`, `!$`, `!n`, `!prefix`, `^old^new`, `shell_history`, `fc` and
  `source`.
- Completion of the arguments of other programs: `complete` declares rules,
  imports the completion files of fish, lists the words of a source and reads
  the flags of a program from `PROGRAM --help`; the sources are files,
  directories, programs of `PATH`, git branches, tags and remotes, hosts of
  `ssh` and variables.
- `nurt_correct::shellrc` translates `alias`, `unalias`, `source`, `PS1=`,
  `bind`, `set -o vi`, `history`, `fc`, `complete`, `compgen`, `Set-Alias`,
  `New-Alias`, `Set-PSReadLineOption`, `Set-PSReadLineKeyHandler` and
  `function prompt` into the words of the shell of `nurt`, and translates whole
  `.bashrc` and PowerShell profile files.
- The session state that outlives a call: with `session.id` (`NURT_SESSION`),
  `nurt -c` keeps `cd`, `export`, `unset`, `alias` and the functions between
  calls in `shell-sessions/<name>.json` of the state directory until
  `session.ttl` passes without a call, so an agent that calls the shell once
  per command sees the directory and the variables of the earlier calls.
- The guides `login-shell` and `interactive-shell`, and the sections
  "Configuring the shell" of the guides `bash-migration` and
  `powershell-migration`.
- The parameter `terminal` of `run` starts a program on a pseudoterminal
  (Linux and macOS: `posix_openpt`; Windows: ConPTY). In an interactive session
  (`nurt repl`, or a command line that runs from a terminal) the program gets
  the terminal of the user: raw mode, the size of the window, Ctrl-C and the
  other control keys, and the state of the terminal is restored when the
  program ends or stops. Outside a terminal the pseudoterminal is captured, with
  `stdin` as its input. The parameter `answers` replies to the questions of a
  captured program with `{prompt: /regex/, text: "answer"}`.
- The error `E_INTERACTIVE`: a known interactive program (editors, pagers,
  `top`, `ssh` without a command, `git commit` without a message,
  `git rebase -i`, interpreters and database clients without a script) started
  where there is no terminal to give, or a question of a captured program that
  no answer matches. The message names the form that works without a terminal.
- Job control with a terminal in `nurt repl`: Ctrl-Z stops the program and
  returns to the prompt, `fg` gives the terminal back and continues it, `bg`
  continues it without the terminal, `jobs` lists the programs on a terminal,
  `kill` ends one, and `wait` waits for the jobs of the session. A job can be
  named `%1`. On Windows the session suspends the processes of the job object on
  Ctrl-Z.
- Translation of `fg`, `bg`, `wait` and `kill` with `%N` of bash into the
  commands of the jobs of Nurt, and of `Get-Job`, `Wait-Job`, `Receive-Job`,
  `Stop-Job`, `Remove-Job` and `Start-Job -FilePath` of PowerShell.
- On Linux the administration commands use system calls, netlink and D-Bus
  instead of starting programs: `sysctl.set` reads and writes the files below
  `/proc/sys`; `mount` and `unmount` use `fsopen(2)`, `fsconfig(2)`,
  `fsmount(2)`, `move_mount(2)`, `mount(2)` and `umount2(2)` and read
  `/proc/self/mountinfo`; `modules.load` and `modules.unload` use
  `finit_module(2)`, `init_module(2)` and `delete_module(2)` with `modules.dep`
  and `/proc/modules`; `network.route_add` and `network.route_remove` use
  rtnetlink; `network.dns_set` uses systemd-resolved, `clock.timezone_set` and
  `clock.ntp` systemd-timedated and `power.restart`, `power.shutdown` and
  `power.cancel` systemd-logind on the system bus; `clock.set` uses
  `clock_settime(2)`. The interface is detected when the operation starts. A
  system without it, a module or mount that needs the configuration or the
  helpers of the program, runs the program as before, and the report carries
  the new note `native_fallback` (severity `notice`) with the detail
  `fallback: program` and the reason. A refusal of the interface itself ends
  the command like the refusal of the program, with `E_PERMISSION` or
  `E_PRIVILEGE`. The journal, `undo` and `preview: true` are unchanged.
- A system program that is not installed ends an administration command with
  `E_EXTERNAL_MISSING`, and its `fix` names the package of the distribution
  (read from `/etc/os-release`) as a `package.install` program or, for Alpine,
  as the command line of `apk`; the error of a missing package manager has a
  `fix` as well.
- The crate `nurt-node-typescript`: TypeScript type stripping with the
  behavior of Node.js 26 for the Node host. `strip_types` replaces the type
  syntax of `.ts`, `.mts` and `.cts` sources with spaces, so every remaining
  token keeps its line and column and no source map is needed. It uses
  `swc_ts_fast_strip` 59.0.1, the library of the `amaro` module of Node.js
  26.14.0, in the same strip-only mode. `enum`, `namespace` with code,
  parameter properties, import aliases, `export =`, angle-bracket assertions
  and the keyword `module` end with `ERR_UNSUPPORTED_TYPESCRIPT_SYNTAX` and the
  message of Node.js; a parse error ends with `ERR_INVALID_TYPESCRIPT_SYNTAX`.
  The crate also holds the flags `--no-strip-types`,
  `--no-experimental-strip-types`, `--experimental-strip-types` and
  `--experimental-strip-private-modules`, the module kind of `.ts`, `.mts` and
  `.cts` files, and the rule that refuses TypeScript below `node_modules`
  (`ERR_UNSUPPORTED_NODE_MODULES_TYPE_STRIPPING`) unless the package is private
  and the flag is given. The page `docs/site/node-typescript.md` describes the
  use.
- A native extension can bind its commands to functions of a library. The
  table `[stage.call]` of the manifest names the symbol and the C signature
  (`args`, `returns`: `i32`, `i64`, `u32`, `u64`, `bool`, `f64`, `text` and, for
  an argument, `buffer`), and the key `ext.system_library` names a library
  that the loader of the system resolves, such as `libm.so.6`. A signature is a
  call of arguments that take one machine word each (at most 6), or of at most
  4 `f64` arguments with an `f64` result; every other signature is refused
  with `E_CATALOG`. The command is an external effect that cannot be undone:
  its plan does not call the function, and the report lists the call among the
  irreversible effects. The form needs the new Cargo feature `native` of
  `nurt-cli` and `nurt-core` and `ext.native = true`; the engine then registers
  the installed native extensions. The page Security gives the reasons why the
  language has no command that calls an arbitrary function of a library, and
  the nearest safe forms.
- `nurt ext` is a package manager for extensions, at the level of `npm
  install`. `ext install SOURCE` takes a directory, an archive (`.tar.gz`,
  `.tgz`, `.tar`), an `https` address with `--sha256`, a Git repository
  (`git+https://host/repo.git#REV`) or a registry entry (`NAME`,
  `NAME@REQUIREMENT`, with `--registry URL` or `NURT_EXT_REGISTRY`). The
  digest of every package is checked; the SSH signature (namespace
  `nurt-ext`) of an archive is checked against the keys of the file
  `trusted-keys` of the extension directory, which `ext trust KEY` extends
  and `ext trust --list` shows. The installed package is recorded in the lock
  file `.nurt.ext.lock` (`format = "nurt-ext-lock/1"`), `ext install` without
  a source installs the packages of the lock file exactly, `ext update [NAME]`
  installs the newer versions that the requirements allow, and `ext remove`
  deletes the entry. An archive is unpacked as regular files and directories
  only, within limits of size and number of entries. The registry is a
  directory of static files `NAME/index.toml` (`format =
  "nurt-ext-index/1"`). The specification is in
  `docs/reference/extensions.md`; the package logic is in the module
  `nurt_ext::package`.
- `nurt test [--filter TEXT] [--timeout T] [--bail] [--list] [--json |
  --format F] [--verbosity V] [PATH…]` runs the tests of Nurt scripts, the
  counterpart of `node --test`, Pester and bats. A function `define
  test_NAME()` without parameters is a test, and a file without one is a test
  of its own; a directory is searched for `*.test.nurt`. Each test runs as the
  program of its file followed by the call of the function, in a sandbox: a
  fresh directory is its `base`, its journal session is undone with `undo
  session: true` and the directory is removed when it ends. The assertions are
  the stages `assert` and `verify`; the report lists the failed tests with the
  code and message of their error and ends with the counts, the format `json`
  lists every test, and the exit code is 0 when all tests passed and 1
  otherwise. The guide `script-tests` describes the form.
- `jobs` takes a list of identifiers in `id`: `jobs ["j1", "j2"] until:
  all_finished wait: 10m` returns one record per named job in one step and
  waits for them together, the collection of the results of tasks started in
  the background (`Promise.all`, `wait PID…`, `Wait-Job`). An unknown
  identifier fails the call with `E_UNKNOWN_JOB` before anything is waited
  for, and a list is refused with `view: output` and `view: result`.
- `jobs … until: any_failed` ends the wait at the first job that does not end
  with `exited`, or when every job has ended, so a caller can stop the
  remaining jobs at the first failure. The guide `parallel-tasks` states the
  equivalents of `Promise.all`, `Promise.race`, `xargs -P`, `wait`,
  `ForEach-Object -Parallel` and `Stop-Job`, with the limits of concurrency
  and of time and the cancellation of each form.
- `http.serve` serves HTTP/1.1, HTTPS and WebSocket from a program, the server
  that Node.js builds with `http.createServer` and the `ws` package. It serves
  the static files of `root` (types by extension, `ETag` and `304`, no `..`,
  links out of the root or hidden files), hands every other request to the
  pipeline `handler` as a `map` record and turns the records it returns into
  the response (`status`, `body`, `json`, `file`, `headers`, `content_type`,
  `location`), so `filter` on `path` and `method` is the route table. The
  pipeline `websocket` answers the events `open`, `text`, `binary` and `close`
  of the endpoint `ws_path`, and `on_listen` runs once with the bound address,
  which gives the port picked by `port: 0`. `cert` and `key` switch the server
  to TLS 1.2 and 1.3 from PEM files. Every size, wait and number is limited
  (`max_body`, `max_response`, `max_message`, `max_connections`, `rate_limit`,
  `request_timeout`, `handler_timeout`); a request over a limit is answered
  with 400, 408, 413, 429, 431, 503 or 504 and never reaches a pipeline, and
  the message of a failed pipeline is logged and not sent to the client. The
  server stops on cancellation, after `duration` or after `max_requests`
  responses and returns one record with its counters. It is a server stage:
  the pipelines of one call run one at a time on the thread of the command,
  and `spec/stages.md` states the event model and the limits (section 13).
- `ws.connect` is a WebSocket client (`ws://`, `wss://`): it sends the messages
  of `send`, waits for `receive` messages and returns each as a record, with
  `headers`, `protocol`, `ca`, `max_message` and a `timeout` for the whole
  exchange. Both commands are irreversible effects of the kind `network`; the
  guides `bash-migration` and `powershell-migration` state the equivalents of
  `python3 -m http.server`, `websocat`, `HttpListener` and `ClientWebSocket`.
- `watch` reports the changes of files and directories as they happen, the
  counterpart of `fs.watch`, `chokidar`, `inotifywait`, `fswatch` and
  `System.IO.FileSystemWatcher`. It returns one record for each `create`,
  `modify`, `remove` or `rename` (`event`, `path`, `type`, `at`, and `from` for a
  rename), as a lazy stream that a stage after it sees at once; `events`,
  `glob`, `recursive` and `debounce` select and merge the changes, and `count`
  and `duration` end the command, which otherwise runs until the execution is
  cancelled. The command only reads and opens no journal operation; its static
  check reports the paths and the wait.
- `stdin` reads the standard input of the process as records, the counterpart of
  `process.stdin` and `fs.readFileSync(0)` of Node.js, `cat` and `read` of a
  shell and `$input` of PowerShell, so that a program of the language can be a
  filter. The form `as` gives one record for each line (`lines`, the default),
  one record with the text, the items of a JSON document or the bytes; the read
  is bounded by `max_bytes` and `timeout`. A terminal is refused with
  `E_INTERACTIVE` unless `terminal: true`, and in `nurt serve`, `nurt mcp` and
  `nurt lsp`, where the standard input carries the protocol, the command ends
  with `E_UNSUPPORTED`.
- The guide `nodejs-to-nurt` is the cheat sheet from Node.js to Nurt: for what a
  script does with files, JSON, programs, concurrency and time, HTTP,
  WebSocket, events and the standard input, packages, tests and native code,
  it gives the form of Nurt that does the same, and it lists what has no
  counterpart (`async` and `await`, `EventEmitter`, the modules of npm in a
  program, classes).
- The crate `nurt-shcompat` and the specification `spec/shell-compat.md` of
  the interpreter of the POSIX sh and bash languages, with which Nurt runs as
  `/bin/sh` and `/bin/bash`. This change holds the types of the interface
  (`Dialect`, `Request`, `Outcome`, `ShellOptions`, `ParseError`); the
  expansions, the execution and the commands follow in separate changes.
- The parser of `nurt-shcompat` (`parse`, `Parser`, module `ast`): the POSIX
  shell grammar with the bash extensions `[[ ]]`, `(( ))`, arrays, `select`,
  `coproc`, `case` terminators `;&` and `;;&`, process substitution, extended
  glob groups, `$'...'` and every form of `${...}`. It reads here-documents,
  expands aliases at read time and reports errors in the wording of bash.
- The expansion of words in `nurt-shcompat`: brace expansion, tilde expansion,
  every form of parameter expansion (`${...}` with defaults, trimming,
  replacement, substrings, case changes, indirection and the `@` transforms),
  command, arithmetic and process substitution, word splitting by `IFS` with
  the POSIX rules, and pathname expansion with bracket expressions, extended
  groups, `globstar`, `nullglob`, `failglob`, `dotglob`, `nocaseglob` and
  `GLOBIGNORE`. Arithmetic follows bash: 64-bit wrapping integers, all
  constant forms, assignments, `++`, `--` and the conditional operator.
  Variables hold scalars, indexed arrays and associative arrays with the
  attributes `export`, `readonly`, `integer`, `lower`, `upper`, `capitalize`
  and `nameref`.
- The executor of `nurt-shcompat`: lists, and-or lists, pipelines with
  `PIPESTATUS`, `pipefail` and `lastpipe`, simple and compound commands,
  functions, subshells, background jobs, command and process substitution,
  here-documents and here-strings, every redirection of bash including
  `{name}>` and `/dev/tcp`, `set -e` with the `ERR` trap, `trap`, `coproc`,
  `select`, `[[ ]]` with regular expressions and `BASH_REMATCH`, and the
  builtins `: . [ alias bg break builtin caller cd command compgen complete
  continue declare dirs disown echo enable eval exec exit export fc fg getopts
  hash help history jobs kill let local mapfile popd printf pushd pwd read
  readarray readonly return set shift shopt source suspend test times trap type
  typeset ulimit umask unalias unset wait`. Functions are exported to child
  shells with `export -f` as `BASH_FUNC_name%%`.
- The functions `execute` and `execute_in_process` of `nurt-shcompat` and the
  reader `parse_command_line` of the command line of the shell
  (`-c`, `-s`, `-i`, `-l`, `-eux...`, `-o name`, `-O shopt`, `--login`,
  `--posix`, `--rcfile`, `--version`, `--help`). The interpreter needs a Unix
  system. The example program `shell` runs the interpreter for the tests.
- The interactive shell of `nurt-shcompat`: the line editor with history and
  completion (commands, variables, `complete` specifications, file names), the
  prompts `PS1` and `PS2` with `PROMPT_COMMAND`, history expansion (`!!`, `!$`,
  `^old^new`), notices about finished and stopped jobs, job control with the
  terminal given to the foreground process group, and the startup files of
  bash and sh (`/etc/profile`, `~/.bash_profile`, `~/.bashrc`, `BASH_ENV`,
  `ENV`, `--rcfile`, `--norc`, `--noprofile`).
- The conformance tools of `nurt-shcompat` in `tools/shcompat`: `fetch-oils.sh`
  (pinned revision of the Oils spec tests with a SHA-256 check),
  `spec_runner.py` (runs the spec tests in bash, dash, `nurt bash` and
  `nurt sh` and writes `tests/shcompat/REPORT.md`), `run-conformance.sh`, the
  integration scenarios of `tests/shcompat/integration` (initramfs-tools,
  maintainer scripts of dpkg, `rustup-init.sh`, configure) and the acceptance
  scenario `debian-acceptance.sh` that removes bash and dash from Debian 13.
- The entry point `nurt_shcompat::run(Invocation)` that the executable calls
  when it runs as `sh`, `dash`, `ash` or `bash` or as `nurt sh` and
  `nurt bash`, and `nurt_shcompat::compat_label` that gives the report note
  `compat: sh` or `compat: bash`. The crate depends on `nurt-interp-host`.
- The package `nurt-shell` (`packaging/deb/build-shell-deb.sh` and the
  subpackage of `nurt.spec.in`): it links `/usr/bin/sh`, `/usr/bin/bash`,
  `/usr/bin/rbash` and `/usr/bin/dash` to `nurt`, lists the shells in
  `/etc/shells` and replaces the packages `bash` and `dash`. The guide
  `login-shell` describes the replacement.
- Specification of the control flow and error handling of release 0.1.6
  (`spec/grammar.md`, `spec/syntax-tree.md`, the schemas `nurt-ast-1` and
  `nurt-bound-1`): the chain `A && B || C` of pipelines, calls, `break`,
  `continue`, `return` and `exit`; `try { … } on_error as e { … } finally { … }`;
  the cleanup declarations `on_exit { … }` and `on_signal interrupt { … }`;
  `return` with a value and the result type of a function
  (`define f(n: int): int { … }`); `exit N`; `import "lib.nurt"`; the block
  `with cwd: … env: … { … }`; and the range source of `each` with the option
  `step`. Syntax tree version 1.2 (`nurt-ast/1` and `nurt-bound/1`); documents
  of version 1.1 are read unchanged.
- The parser, the printer and the validator of the syntax tree read, print
  and check the new statements; `&&` and `||` are tokens of the language and no
  longer foreign tokens of the tolerant lexer.
- Control flow and error handling of release 0.1.6 run: the chains `A && B` and
  `A || B` (a chain is one journal entry, all or nothing);
  `try { … } on_error as e { … } finally { … }`, which rolls the body back
  before the handler runs; the cleanups `on_exit { … }` and
  `on_signal interrupt { … }`, which run after an error, an interruption or an
  `exit`; `return` with a value, typed results of functions, recursion and calls
  of functions in the expressions of conditions and values; `exit N`, which the
  command line returns as its exit code through the new report member `exit`;
  `each 1..10 as n step: 2`; `import "lib.nurt"` with a check of the owner and
  of the permissions of the file, a check of cycles and a path relative to the
  importing file; and `with cwd: … env: … { … }`.
- The bash translation of `exit`, `return`, `source` and `.`, `trap` on `EXIT`,
  `INT`, `TERM` and `HUP`, lists joined by `&&` and `||` that no condition
  expresses, and groups `{ …; }`. The migration guides and the language page
  describe the forms, with their Polish translations.
- The bash translation of subshells `( … )` (a `steps` block), the arithmetic
  `for ((i=A; i<=B; i+=S))` with written-out bounds (`each A..B as i step: S`),
  `select` (`repeat until: false` with `ask … choices:`), `read -p` (`ask`),
  `while read l; do … done < FILE` (`each (lines "FILE")`) and `eval "text"` of a
  text written in the script. `nurt migrate` submits these statements, and the
  classes, workflows, data sections and labels of PowerShell stay the only
  constructs reported as impossible; the loops, conditions, functions, `try`,
  `trap`, `return`, `exit`, dot sourcing and `Invoke-Expression` of PowerShell go
  to the translation. The cheat sheets of bash carry the rules B50a to B50d.
- The trace of the execution, the equivalent of `set -x` and
  `Set-PSDebug -Trace 1`: the call option `trace` (command line `--trace` of
  `exec`, `run` and `script`) and the block `with trace: true { … }` write one
  line per statement, branch of a `when`, iteration and `let` into the new
  report member `trace`. The report member `exit` is documented in
  `spec/report.md`.
- The command `eval "<program>"` runs a text as a Nurt program and returns its
  records, the Nurt form of `eval` of a shell and of `Invoke-Expression`. The
  text goes through the same front end, binder, planner and executor as any
  program; only a program that reads runs, and a text that changes the world or
  calls `eval` is refused with `E_ARG`.
- The command `ask "<question>" [choices: […]] [default: "x"]` reads an answer
  from the user at a terminal and returns it, the Nurt form of `read -p`,
  `select` and `Read-Host`. A call without a terminal for the user ends with
  `E_INTERACTIVE` and a `fix` that makes the answer a parameter of the script.
- A call of a function of the program may stand in an argument of a stage
  (`evaluate fact(5) + 1`, `write "/srv/out.txt" label(3)`): it runs once,
  before the stage, and its value is the argument. A function that changes the
  world is still called as a statement.
- Closures and higher-order functions: a `define` in the body of a function
  sees the names of the enclosing function with the values they had when it
  ran, and `call("name", argument, …)` calls the function that a text names, so
  a function can be the parameter of another one. `call` refuses a function
  that changes the world; a `define` is still refused inside any other block.
- `help functions` shows the guide of functions: definition, results, calls in
  expressions and in arguments of stages, recursion, closures and `call`.


- `let name = expression`: the right side of a `let` may be an expression that
  starts with a literal, `-`, `not`, `(`, `[`, `{` or with a reference followed
  by an operator (`let i = 0`, `let next = @i + 1`). The syntax tree is
  unchanged: the value is the `let` of `evaluate expression`.
- Compound assignment `name += expression`, with `-=`, `*=` and `/=`, as the
  concise form of `let name = @name op expression`; a counter or a sum works in
  `while`, `each` and `repeat`.
- The operators `%` (remainder) and `**` (power, right associative) and the
  assignments `%=` and `**=`. The syntax tree has no node for them: `a % b` is
  the call `mod(a, b)` and `a ** b` is the call `pow(a, b)`.
- Numeric functions `mod`, `pow`, `quotient` (integer division), `bit_and`,
  `bit_or`, `bit_xor`, `bit_not`, `shift_left`, `shift_right`, `choose`
  (the conditional `a ? b : c`), `to_int` and `to_number`.
- Text functions `substring`, `strip_prefix` and `strip_suffix` (a text, a
  `glob(…)` or a regular expression, the shortest or the longest match),
  `replace_first`, `split`, `join`, `pad_left`, `pad_right`, `repeat_text`,
  `index_of`, `upper_first`, `lower_first`, `default` and `require`, the
  conversion `to_text`, and `format(template, argument…)` with placeholders
  `{}`, `{n}` and layouts such as `{:05}`, `{:>8}`, `{:.2}` and `{:x}`. A
  `let` that holds one record with one value is that value in their
  arguments.
- The names `substr`, `indexOf`, `parseInt`, `toString`, `padStart`,
  `sprintf`, `coalesce` and other names of the shells and of JavaScript are
  corrected to the new functions.
- Values in a text: `"{@dir}/file"` inserts the value of `@dir` as one piece
  of text, with no splitting into words and no expansion of patterns. The
  parser reads it as `format("{}/file", @dir)`; `{@` opens a place, a `{`
  without `@` is literal and `{{@` is the characters `{@`. A place in the
  statements of `sql`, in the one-text line of a shell of `run` and in a
  regular expression is rejected with a fix (`params`, a list of arguments,
  `regex_escape`). New function `regex_escape`.
- The printer writes `format("…{}…", @a)` with references only as the text
  `"…{@a}…"`, so a translated program is as short as the shell word.
- Translation of bash: `NAME=value` on its own line is `let name = evaluate
  "value"` (a number for bare digits); `$VAR` in a word is a place for a value
  (`"$BASE/app"` is `"{@base}/app"`); `$(( … ))` is an expression (the integer
  division `/` is `quotient`); `${v#p}`, `${v##p}`, `${v%p}`, `${v%%p}`,
  `${v/a/b}`, `${v//a/b}`, `${v:0:5}`, `${#v}`, `${v^^}`, `${v,,}`, `${v^}`,
  `${v:-x}`, `${v:?m}` and `${v:+x}` are functions of the value. A line that
  holds only assignments is read as bash.
- The function `regex_replace(text, pattern, replacement)`.
- Translation of PowerShell: an expression on the right side of `$name =` is
  read by the precedence of PowerShell: `+ - * / %`, `-eq -ne -lt -le -gt -ge
  -and -or -band -bor -bxor -shl -shr -match -notmatch -contains -in`, `-f`
  (`'{0}/{1}' -f $a, $b` is `"{@a}/{@b}"`), `-replace`, `-split`, `-join`,
  `1..10`, `"text $var"`, the methods `Length`, `Substring`, `Replace`,
  `ToUpper`, `ToLower`, `Trim`, `StartsWith`, `EndsWith`, `Contains`,
  `IndexOf`, `PadLeft`, `PadRight`, `Split` and `ToString`, and
  `[math]::Pow`, `Abs`, `Min`, `Max` and `Round`.
- Translation of the environment of a session: `export NAME=value` and
  `unset NAME` of bash, and `$env:NAME = value`, `$env:NAME = $null` and
  `Remove-Item Env:NAME` of PowerShell, are `session env: {"NAME": "value"}`
  (`null` removes the variable) when no program follows them; before a program
  the variable stays in that `run` as `env:`. Consecutive `export` and `unset`
  lines are one call.
- Facts of the running program in expressions: `pid()`, `parent_pid()` (Linux),
  `hostname()`, `elapsed()` (a `duration`) and `env(name)` (the environment of
  the engine process, `null` when unset). The names `getpid`, `getppid`,
  `gethostname` and `getenv` are corrected to them. Translation of bash: `$$`,
  `$PPID`, `$HOSTNAME`, `$RANDOM` (`random(0..32767)`) and `$#` (`len(@args)`);
  of PowerShell: `$PID`, `$env:NAME` in an expression, `$env:COMPUTERNAME`,
  `[Environment]::MachineName`, `::ProcessId`, `::GetEnvironmentVariable` and
  `[Environment]::SetEnvironmentVariable` with the process scope.
- `each` visits the integers of a range with both bounds (`each 1..10 as n`);
  a range of more than 100 000 items or without a bound is `E_INVALID_VALUE`.
- Functions of lists, time and URLs: `sum`, `sort` (ascending or `"desc"`),
  `reverse` and `at(list, index)` for the lists of scalars that an expression
  holds, `format_time(instant, layout[, zone])` and `time_parts(instant[,
  zone])` (a map with the year, the month, the day, the time, the weekday and
  the Unix seconds in a time zone), and `url_encode(text)`.
- Translation of the brace expansion of bash: `{a,b}`, `{1..10}`, `{01..10}`,
  `{1..10..2}` and `{a..e}` in the words of a command are expanded as the shell
  does (`rm -f /srv/{a,b}.tmp` is `remove "/srv/a.tmp" "/srv/b.tmp"`), up to
  1000 words; `for i in {1..10}` is `each 1..10 as i`.
- The Authenticode signature of the release no longer rests on a self-signed
  certificate: Windows reported an untrusted root, the signer "Danaco Nurt" and
  no address. `nurt.exe` and the setup files are signed as
  `CN=Danaco Holding Group Sp. z o.o.` with a certificate issued by the
  certification authority `CN=Danaco Holding Group Root CA`, and
  `tools/release/build-release.sh` stops the release when
  `osslsigncode verify -CAfile packaging/release/danaco-root-ca.pem` fails or
  when the signer or the chain is not the Danaco one; an untrusted chain was
  only a warning before.

### Changed

- The Windows administration no longer starts PowerShell. Firewall rules,
  routes and name servers use `reg` and `netsh`, the clock uses the registry,
  `sc`, `net` and the native `SetSystemTime`, account reads and password changes
  use the native `NetUser*` functions, and disks use `diskpart` and `format`.
  `disks.resize` on Windows ends with `E_UNSUPPORTED`.
- The program `shell-replacement` of the crate `nurt-bench` has no default
  corpus and no default command directory. Further command directories come
  from the option `--commands DIR` (repeatable) and from the environment
  variable `NURT_AGENT_COMMANDS`, so a user measures the transcripts of their
  own agents. `docs/conventions/shell-replacement-measures.md` describes the
  format of the command files and how to build them with
  `tests/corpus/prepare/extract_transcripts.py`.
- `tests/corpus/prepare/redact.py` contains no names of a particular server.
  The names that it cannot know come from an optional names file with one
  regular expression per line, the third argument of `extract_transcripts.py`.


- Accounts, groups, partitions, file systems, the firewall and the package
  managers keep using the programs of the system (`useradd`, `usermod`,
  `userdel`, `groupadd`, `groupdel`, `gpasswd`, `chpasswd`, `parted`, `mkfs.*`,
  `nft`, `ufw`, `firewall-cmd`, `apt-get`, `dnf`, `pacman`, `zypper`). The
  administration guide explains why `/etc/passwd`, `/etc/shadow` and
  `/etc/group` are not edited directly.
- The program `shell-replacement` of the crate `nurt-bench` measures the replacement of bash and PowerShell: M1 (commands of agents that run without a shell), M2 (calls and characters of reference tasks) and M3 (scripts that `nurt migrate` translates in whole). It runs a built `nurt` and runs nothing of the corpus. The corpus is in `tests/corpus`, the baseline of the release 0.1.5 in `tests/corpus/BASELINE-0.1.5.md` and the description in `docs/conventions/shell-replacement-measures.md`.


- The README of `tools/release` describes the release and the build mode of
  `build-release.sh`, the checks before the build and how the macOS archives
  that the workflow `release.yml` builds join the release and `checksums.txt`.
- `next` gives a part of the lines that a long `run` left out of the size of
  the `limit` of the call or, without it, of `output.first_chars` divided by
  100 (1000 lines with the default), and never fewer lines than the first
  response showed. The part was the size of the first response, so the output
  of a `run` of 3000 lines was read 5 or 60 lines at a time. A part of records
  or of text keeps the size of the first response.
- A result of a call without `limit` that has up to a page and half of it (75
  records or changes with the default page) is given whole, with no
  `next_cursor` and no continuation: the cut left a few records for one more
  call. A call with `limit` gets exactly that many.
- `packaging/release/danaco-nurt-codesign.pem` is the certificate of the signer
  issued by the Danaco authority `packaging/release/danaco-root-ca.pem`
  (SHA-256 `72:A6:A4:F3:70:53:47:0E:03:37:0D:1C:D7:E5:FA:E2:48:35:9A:65:44:56:82:A7:23:30:82:41:C2:D2:E6:D0`).
  The self-signed certificate of the releases 0.1.1 to 0.1.5 is kept as
  `packaging/release/danaco-nurt-codesign-0.1.1-0.1.5.pem`. `SECURITY.md`, the
  installation guide, the README files of the setup wizard and of the release
  scripts and the page on the supply chain describe the authority, its
  fingerprint, its installation on Windows (`certutil -addstore Root`) and the
  verification with `Get-AuthenticodeSignature` and `osslsigncode`.


- `docs/guides/powershell-migration.md` states the real state of the elevation
  service: the backend `broker` is reported as `not_installed`; the page named
  release 0.1.3.

- `nurt migrate` and the messages of the corrections no longer propose a shell
  for what they cannot translate. The header of the program file and the
  report name the places of the untranslated statements (`untranslated`:
  `line 7`, `lines 7, 12`) instead of the program `run ["bash", "script.sh"]`
  (`run ["pwsh", "script.ps1"]`). The member `fallback` of the report and
  `ScriptLanguage::interpreter` are removed. The error of a construct without
  a translation (`for ((…))`, `select`, `eval`, subshells) names the forms of
  Nurt that replace it and has no `fix` that runs `bash -c`. The parameter
  `shell` of `run` stays as a mode of compatibility only; the documentation
  of `run`, of the bash and PowerShell guides and of `nurt migrate` is updated.

### Removed

- The file `tests/corpus/agent-commands/transcripts.jsonl`, which held commands
  from transcripts of agents on the development server, and the values of the
  baseline of the release 0.1.5 that were weighted with it. The committed
  corpus holds public sources only (tldr-pages, Terminal-Bench and the scripts
  of this repository).

### Fixed

- `packaging/release/render.py` rendered every `*.in` file of `packaging/`,
  including `windows-installer/setup.rc.in`, which the build script of the
  setup wizard fills (`@VERSION_COMMA@`), so the render of the package manifests
  and four tests failed since the setup wizard was added in 0.1.2. The
  directories of build templates (`windows-installer`) are skipped, and a test
  checks the rule.
- The copies of the workflows in `packaging/ci` (`release.yml`)
  was not updated with `.github/workflows` since 0.1.2 and lacked the macOS
  job and later changes; it equals the installed workflow again, apart from
  the path fields of the header, as `test_ci_tools` and `test_musl_build`
  require.
- `head`, `tail` and `grep` after a program are folded into the parameters of
  `run` only at the end of the pipe; `a | grep x | b` no longer gives `b` the
  unfiltered output of `a`.


- `exit_code` in a condition after a program that was run by a statement of
  its own (`run ["make"]` followed by `when exit_code != 0 { … }`) is the exit
  code of that run; before, the name was unknown there.
- The result of an `each` that only reads is the records of all its
  iterations; before, it was the records of the last iteration.
- `tools/release/build-release.sh` no longer leaves targets out of a release
  without a word. A run with `--sign` or `--codesign` builds the full set of
  six targets (Linux gnu and musl for x86_64 and aarch64, Windows for x86_64
  and aarch64) and refuses `--no-windows`, `NURT_RELEASE_MUSL=0` and
  `NURT_RELEASE_AARCH64=0`; `auto` is kept for a build without signing, which
  now logs every skipped target with the reason. Before anything is built, the
  script checks the installed Rust targets (`rustup target list --installed`),
  zig, `cargo-xwin`, clang, the resource compiler and `llvm-objcopy`, and stops
  at once with every problem listed and the fix (`rustup target add ...`, the
  `RUSTUP_HOME` that was searched). In 0.1.5 the build skipped the musl and
  Linux aarch64 targets because their libraries were not installed, and the
  build of `aarch64-pc-windows-msvc` failed after more than ten minutes.
- The process tests of `nurt-cli` that keep a private journal directory
  (`.nurt-journal-test-*`) now remove it from every ancestor of their
  temporary directories and from `$HOME` when the test ends for any reason,
  including a failed assertion; before, the directory created above the
  working directory of a volume stayed behind.
- A cancellation request written while its job ends no longer stays behind
  in the control directory of the job: the job removes the requests nobody
  took when it records its end (a stop is answered with the final record, a
  suspension or resumption is refused), and `cancel` withdraws a request that
  it wrote after the job had ended.
- The group `directory` with seven commands for Active Directory and other
  LDAP servers, on Linux, macOS and Windows (decision D4 of the release 0.1.6):
  `directory.find` (users, groups, computers and organizational units by
  name, wildcard, distinguished name, GUID or SID, with a filter, the state of
  accounts, the members of a group with nested groups, chosen attributes and
  typed values), `directory.create`, `directory.modify` (attributes, name and
  container), `directory.remove` (with the objects below it), `directory.member`
  (add and remove members, any size of group), `directory.password` and
  `directory.account` (enable, disable, unlock). They replace the `Get-AD*`,
  `New-AD*`, `Set-AD*`, `Remove-AD*`, `Add-ADGroupMember`,
  `Remove-ADGroupMember`, `Set-ADAccountPassword`, `Enable-ADAccount`,
  `Disable-ADAccount`, `Unlock-ADAccount` and `Search-ADAccount` cmdlets of
  PowerShell, so that PowerShell is not needed for the administration of a
  domain. The connection is LDAP over TLS with Rustls, paged searches and a
  simple bind; Kerberos uses SSPI on Windows and GSSAPI with the feature
  `gssapi`, NTLM uses the feature `ntlm`. A password is sent only over TLS and
  is masked in the journal and the report. Creating an object, changing it,
  changing the members of a group and enabling or disabling an account are
  undone by `undo`; a removal, a password reset and the lifting of a lockout
  are named irreversible in the preview. The server, the name that binds and
  the password come from the parameters or from `NURT_DIRECTORY_SERVER`,
  `NURT_DIRECTORY_USER` and `NURT_DIRECTORY_PASSWORD`. The catalog has 206
  commands in 15 optional groups.
- The group `hyperv` with six commands for Hyper-V on Windows (decision D4 of
  the release 0.1.6): `vm.list` (machines, switches, checkpoints, memory,
  processors, disks and network adapters), `vm.power` (start, stop, save,
  pause, resume, reset, with the wait for the new state), `vm.checkpoint`
  (create, apply, remove), `vm.create` (a machine or a virtual hard disk),
  `vm.modify` (name, memory, processors) and `vm.remove`. They replace the
  `Get-VM`, `Start-VM`, `Stop-VM`, `Save-VM`, `Suspend-VM`, `Resume-VM`,
  `Checkpoint-VM`, `Restore-VMSnapshot`, `Remove-VMSnapshot`, `New-VM`,
  `New-VHD`, `Set-VMMemory`, `Set-VMProcessor`, `Rename-VM` and `Remove-VM`
  cmdlets of PowerShell and work through the CIM provider
  `root\virtualization\v2`, so that the Hyper-V module is not needed. The
  layer of `windows.cim` waits for the jobs that a method starts and passes
  arrays of texts. Power changes, a checkpoint that was taken, a machine or a
  disk that was created and a change of name, memory or processors are undone
  by `undo`; a reset, the application and the removal of a checkpoint and the
  removal of a machine are named irreversible in the preview. The commands end
  with `E_OS_ONLY` on other systems. The catalog has 212 commands in 16
  optional groups.
- The group `iis` with six commands for Internet Information Services (decision
  D4 of the release 0.1.6): `iis.list` (sites, application pools, bindings,
  applications and virtual directories, with the running state when asked),
  `iis.site`, `iis.pool`, `iis.binding`, `iis.app` (applications and virtual
  directories) and `iis.state` (start, stop, recycle). They replace the
  `Get-Website`, `New-Website`, `Remove-Website`, `New-WebAppPool`,
  `Remove-WebAppPool`, `New-WebBinding`, `Remove-WebBinding`,
  `New-WebApplication`, `New-WebVirtualDirectory`, `Start-Website`,
  `Stop-Website`, `Start-WebAppPool`, `Stop-WebAppPool` and
  `Restart-WebAppPool` cmdlets of PowerShell. The commands edit
  `applicationHost.config` at the place of the change and keep the rest of the
  text, through the journal, so that `undo` restores the file; the parameter
  `config` names another file and makes them run on every system. The state is
  read and changed through `appcmd.exe`, and a recycle is named irreversible.
  The catalog has 218 commands in 17
  optional groups.
- The group `remote` with two commands that run work on another host without
  PowerShell remoting (decision D4 of the release 0.1.6): `remote.run` runs a
  program of the language on the host and returns its records, and
  `remote.exec` runs a command line of the host and returns its streams and
  exit code. The transport is the `ssh` program of the system (with
  `BatchMode`, a key and a check of the key of the host) or WinRM
  (WS-Management over HTTPS, with NTLM version 2 or Basic authentication,
  written in the crate `nurt-remote` without a library of NTLM). The program
  of `remote.run` travels as data to `nurt serve` of the host, so no shell
  quotes it; `dry` makes the remote engine only preview the program. A call is
  named irreversible, because the remote engine journals its own changes, and
  a password is masked in the journal and the report. The catalog has 220 commands in 18 optional groups.
- The executable `nurt` is the host of the compatibility interpreters `sh`,
  `bash`, `cmd`, `pwsh`, `node`, `npm` and `npx`. It selects the interpreter by
  the file name of argv[0] (stem without the extension, lower case; `sh`, `dash`
  and `ash` select `sh`, `pwsh`, `powershell` and `pwsh-preview` select `pwsh`,
  `node` and `nodejs` select `node`), by the variable `NURT_PERSONALITY` (a
  value equal to one of the eight names wins over the file name; an empty or
  unknown value is ignored) or by the first argument. The subcommands
  `nurt sh|bash|cmd|pwsh|node|npm|npx` equal the call under that name and pass
  every argument, `--help` included, to the interpreter. The exit code of the
  process is the exit code of the interpreter. Cargo features `sh`, `cmd`,
  `pwsh` and `node` (default on) link the interpreter crates; a build without
  one ends with `nurt: <name> is not available in this build` and exit code 3.
  The new crate `nurt-interp-host` holds the selection and the invocation
  record, with the raw command line of Windows (`GetCommandLineW`).
- `run` falls back to the compatibility interpreters. When `PATH` has no
  program named `sh`, `bash`, `cmd`, `pwsh`, `powershell`, `node`, `npm` or
  `npx`, the Nurt executable starts with `NURT_PERSONALITY` set to that name
  (`pwsh` for `powershell`) and the same arguments. `NURT_PREFER_INTERNAL=1`
  in the environment of the program reverses the order. On Windows a batch
  file starts in the interpreter `cmd` of Nurt when the system has no
  `cmd.exe` or the variable is set. The warning `deprecated: shell` is
  unchanged.
- The Linux and macOS archives hold the symbolic links `sh`, `bash`, `pwsh`,
  `powershell`, `node`, `npm` and `npx` to `nurt`, and `install.sh` creates them next to
  `nurt` (`--no-interpreter-links` or `NURT_INTERPRETER_LINKS=0` creates none;
  a file of the same name that is not a link to `nurt` is left as it is).
- The Windows setup makes `cmd.exe`, `pwsh.exe`, `powershell.exe`, `node.exe`,
  `npm.exe`, `npx.exe`, `sh.exe` and `bash.exe` next to `nurt.exe` (hard links,
  copies where the volume cannot link), puts the folder at the start of
  `PATH`, sets `ComSpec` and sets the commands of the file types `.bat`,
  `.cmd` and `.ps1`, so that a machine can run without those programs. The
  option "Replace cmd.exe (IFEO)" (`--replace-cmd`, for all users, off by
  default) also sets the debugger of `cmd.exe` in Image File Execution
  Options. `--no-interpreters` leaves all of it out. Every change has an
  entry in the journal of the setup (`interpreter_names`, `registry_values`)
  and is reversed by the undo; a value that was changed after the setup wrote
  it stays. The installation guide describes how to remove bash, PowerShell,
  cmd and Node.js afterwards.
- The note `deprecated_shell` (severity `warning`) of the report marks a
  `run` that uses a shell: the parameter `shell`, or the calls
  `run ["bash", "-c", …]`, `["sh", "-c", …]`, `["zsh", "-c", …]`,
  `["pwsh", "-Command", …]` and `["cmd", "/C", …]`. The run works as before.
  The `detail` of the note is `deprecated: shell; use: <program>` with the
  program of Nurt that the correction gives for the line, or
  `deprecated: shell` when the line has no translation, so that the caller
  learns the native form in the same call. The code of the note is in the
  report schema, the generated schemas and the Python binding.
- The commands `signal` and `signals`: `signal` sends any signal of the system,
  by name (`usr1`, `SIGUSR1`) or by number, to a job (its whole process group)
  or to a process record, with `group: true` to the process group of a
  process; `signals` lists the signals with their numbers, default actions
  and Windows equivalents (`kill -l`). On Windows the names map to
  `CTRL_C_EVENT`, `CTRL_BREAK_EVENT`, `TerminateProcess` and the suspension
  and resumption of the threads; a signal without an equivalent fails with
  `E_OS_ONLY`.
- `stop signal:` accepts any signal by name or number; a signal other than
  `terminate`, `kill`, `interrupt` and `hangup` is followed by a kill after
  `grace` when the program goes on.
- The command `exec` replaces the process of the command line by a program
  after the program of the call ended, its journal entry was written and its
  report was printed (`execvp` on Unix systems; on Windows the program runs and
  the console ends with its exit code). The synonym `exec` of `run` of the
  correction tables is removed.
- The parameters `umask`, `max_open_files`, `max_processes`, `max_file_size`,
  `max_stack`, `core_dump: false` and `io_priority` of `run` (`setrlimit` and
  `umask` on Unix systems, `ioprio_set` on Linux, a job object on Windows for
  `max_processes`); `priority` also takes a niceness from -20 to 19.
- The command `renice` changes the scheduling and input and output priority of
  a running job or process (`setpriority`, `ioprio_set`, `SetPriorityClass`).
- The command `disown` detaches a job from its session, and `limits` lists the
  limits and the mask that programs inherit (`ulimit -a`, `umask`).
- `session` keeps `umask`, `max_open_files`, `max_processes`, `max_file_size`,
  `max_stack`, `max_cpu`, `max_memory`, `core_dump` and `priority` for every
  program of the session, as `ulimit`, `umask` and `nice` do in a shell.
- Translations of `kill -SIG`, `kill -l`, `killall`, `pkill`, `ulimit`,
  `umask`, `nice`, `ionice`, `renice`, `exec`, `disown` and `wait` from bash
  and of `Suspend-Process`, `Resume-Process` and `Start-Process -Priority` from
  PowerShell, with entries in the cheat sheets.
- The handlers `on_signal interrupt`, `on_signal terminate` and
  `on_signal hangup` run when the console process receives `SIGINT`, `SIGTERM`
  or `SIGHUP` on Unix systems, or Ctrl-C, Ctrl-Break, the closing of the
  console, logoff or shutdown on Windows; a second signal ends the process at
  once. The cancellation reason `hangup` is new.
- `exec` ends the program as `exit 0` does, so no statement after it runs; in
  the interactive session a line with `exec` ends the session and the program
  takes its place; on Windows a program with `max_cpu`, `max_memory` or
  `max_processes` runs in a job object, as with `run`.
- Translations of `[Environment]::Exit(N)`, `$p.PriorityClass = 'High'` and
  `Get-Process | Stop-Process` from PowerShell, and of `nohup CMD` from bash,
  with entries in the cheat sheets.
- A `let` that holds one record with one value (`let i = evaluate 0`) is that
  value in an expression, so `evaluate @i + 1`, `evaluate (@i) + 1` and
  `while @i < 3 { … }` no longer end with `E_TYPE`; the records stay available
  to `@i |> …`, `each` and `@i.0.value`. A `(evaluate 1)` in a condition gives
  the value, not the record.
- A `let` of a name that is already defined outside the block (in `while`,
  `each`, `repeat`, `when`) replaces that name for the rest of the program
  instead of being dropped at the end of the block, so
  `let i = evaluate 0` followed by `while @i < 3 { let i = evaluate @i + 1 }`
  ends with `i` equal to 3 and no longer runs to the iteration limit. A name
  defined for the first time inside a block is still gone after it.
- A `while` whose first line ends with `{` is read as the Nurt construct and
  no longer taken for the `while … do` of bash, which made
  `while @i < 3 { … }` without `limit:` end with `E_UNCORRECTABLE`.
- The specification `spec/node.md` defines the Node compatibility of release
  0.1.6: `nurt` runs JavaScript and TypeScript under the names `node`, `npm`
  and `npx` on Linux, macOS and Windows (x86_64 and aarch64) without an
  installed Node.js. It fixes the engine (QuickJS-NG through `rquickjs` behind
  the trait `JsEngine`, V8 as a later cargo feature), the target line (Node.js
  26 "Lithium", v26.14.0), the options of `node`, the status of every module,
  module resolution, the package manager (a built-in `nurt-npm` for
  `run`, `exec`, `npx`, `install`, `ci` and related commands, the package
  `npm` on the engine for the others), native add-ons through a Node-API layer
  in Rust (new crate `nurt-napi`; `sharp`, `better-sqlite3`, `bcrypt`,
  `@parcel/watcher`, and `esbuild` as a child process), TypeScript type
  stripping (`node file.ts`, `.mts`, `.cts`, on by default, `--no-strip-types`
  to turn it off) and the acceptance criteria and gates.
- The procedure `spec/node-engine-benchmark.md` and the command
  `nurt-bench suite` measure QuickJS-NG, Boa and `deno_core` with V8 against
  Node.js 26.14.0: start time, compute time (`fib(30)`, sorting, JSON,
  strings, `acorn` and `terser` on large files, `tsc --version`,
  `npm run build`), installation time, test262, the growth of the executable
  and the build time. The suites `js-startup`, `js-compute` and `npm-install`,
  the gates Q-W16-1, C12, C17 and C18, and the program `deno-core-runner` are
  in `bench/suites/` and `bench/engines/`.

### Documentation

- `docs/reference/serve-protocol.md`, `docs/integrators/tool-calls.md` and
  `docs/commands/next.md` state where the size of a response is decided: the
  servers `nurt serve` and `nurt mcp` do not divide a text, the engine does by
  `output.first_chars` (default 100000 since 0.1.5, 500 before it), and a
  response without `continuation` is complete. The server test
  `a_text_up_to_max_chars_arrives_in_one_call_without_a_continuation` checks
  that a text of 40000 characters, longer than any part of 500 characters,
  reaches the client in one content block with `max_chars` unchanged.
- The JavaScript library of Node.js for the Node layer: the new crate
  `nurt-node-lib` embeds the directory `lib/` of Node.js v26.14.0 (MIT license,
  license text in `NOTICE`),
  383 files without `deps/`. `build.rs` compiles every file to engine bytecode
  through `nurt-js`; the feature `source` embeds the text instead. The crate
  lists the built-in modules, the ids of `require('module').builtinModules`
  and the exposure policy of `lib/internal/bootstrap/realm.js`. The binding
  `builtins` of `nurt-node-bindings` serves `builtinIds`, `compileFunction`,
  `natives`, `config`, `hasCachedBuiltins` and `setInternalLoaders` as
  `realm.js` expects, and owns the per-context objects and the tables of
  private and per-isolate symbols. The module `bootstrap` of `nurt-nodehost`
  runs the sequence of Node: the per-context scripts, the `process` object,
  `realm.js`, `bootstrap/node.js`, the web globals, the thread and
  process-state switches, and `process.env`.

## [0.1.6] - 2026-12-03

### Fixed

- `select` yields `null` for a named field that an earlier record lacks only
  when the record is of the same kind as the one that had the field; a record of
  another kind without the field fails with `E_UNKNOWN_FIELD`, so a commit field
  selected from the stream of `git.show` still offers `hunks: false`.
- `help` with `language: pl` answers guides, error codes and searches in
  Polish (the Polish guide translations, new Polish meanings and fixes of all
  error codes, Polish summaries in search results) instead of an English text
  after the notice that the topic is available in English only; the notice is
  removed and a JSON answer names its language in every document.
- A link to a protected path (`/`, a system directory or a home directory) and
  a path through such a link are refused by `remove`, `erase`, `move`,
  `rename` and `copy` like the protected path itself: the check also compares
  the real path of an existing entry.
- `exists` works in every expression, as `evaluate`, `filter`, `select` and
  `let` evaluate it, and not only in the condition of `when` and `while`; it
  asks the file system of the execution.
- The error for a text that is not closed names the cause when a raw text
  `r#"…"#` ended early at a `"#` in its content, and advises more `#`
  (`r##"…"##`); the error for an unclosed raw text names its closing
  delimiter.
- `archive.list` shows the path of every member as the archive stores it, also
  when all members lie under one directory, instead of a path shortened under
  an `under` line.
- `session` shows `base` and `venv` as the stored directories, not as `.` when
  `base` is the base directory of the call, and the help of `session` no
  longer says that it only reads.
- `git.review` finds an AWS secret access key (`aws_secret_access_key`,
  `AWS_SECRET_ACCESS_KEY`, `SecretAccessKey`; 40 characters) and an AWS
  session token, in the forms of `~/.aws/credentials`, `.env`, JSON and YAML.
- `http.request` and `http.download` need an approval to connect to a local
  address (loopback, private, link-local, unique local), judged by the address
  the client connects to, after name resolution and on every redirect.
- The correction of bash habits translates, or names the exact replacement
  for, six habits that ended in a message without a form: `export NAME=value`
  alone in the line is `session env: {NAME: "value"}`; `while read NAME; do …;
  done < file` and `cmd | while read NAME; do …; done` are `each (lines
  "file") as name { … }` with the line as `@name.text`, and a loop without a
  translatable input names that form; `$(…)` inside text names the form
  `let name = <pipeline>` and `@name`, as the language has no interpolation;
  `tail -f` says that Nurt 0.1.5 has no command that follows a file and gives
  `run ["tail", "-f", …] background: true` read with `jobs`; `curl URL | grep
  PATTERN` is `http.request "URL" find: /PATTERN/ find_context: 0` (the
  statement was read as Nurt because the address had no quotes); and `--` ends
  the options of `rm`, `cp`, `mv`, `mkdir`, `touch` and `cat` instead of
  failing with `` `-` cannot directly follow `-` ``.
- `if_match` of `write`, `replace`, `insert`, `edit`, `patch`, `set`,
  `code.edit` and the notebook commands accepts the etag exactly as `info`,
  `lines`, `read` and the reports give it (`<size>-<modified>-<volume>-<id
  low>-<id high>`, optionally followed by `-sha256:<hex>`) and the content
  hash `sha256:<hex>`; `set` and `code.edit` rejected the first form. A tag
  without a hash is compared with the current state of the file as it was
  issued.
- `E_STALE` reports the current etag in the form of the `if_match` that was
  given, and its `fix` is the program with the new etag instead of the same
  failing program.
- The etag of the records of `query`, `symbols`, `outline`, `definition`,
  `references` and `code.read` has one form, the tag with the content hash,
  as `info` and `lines` give it; it was the bare `sha256:<hex>` for part of
  them. `if_match` still accepts the earlier forms.
- The text table of `search` shows the column `text`, as the documentation
  states, instead of `line`.
- `analyze.check` and `analyze.format` no longer report a clean result for a
  project whose tools were not found: when no tool of a language of the project
  is found, both fail with `E_EXTERNAL_MISSING` and the message
  `no tool found for <language>`, which names the programs searched for, instead
  of `0 errors · 0 warnings` or `nothing matched`. The tools are searched for on
  the `PATH` of the process and then in `$GOBIN`, `$GOROOT/bin`, `$GOPATH/bin`,
  `$CARGO_HOME/bin` and `go/bin`, `.cargo/bin` and `.local/bin` of the home
  directory; Python tools are also searched for in `.venv/bin` and `venv/bin` of
  the project. The `duration` of an analysis is the time of the whole command,
  not of its last step, and the programs that only read the project are no
  longer watched for changes, which scanned the whole project directory around
  every run.
- A program with a `select` stage shows every field it names in the text view; `processes |> select pid, name, cpu` no longer drops `cpu`, and the process table lists `cpu` by default. A named field that an earlier record had and a later one lacks is `null` instead of an error.
- A field whose name has a hyphen is written `headers."content-type"` (grammar `postfix`); an error of a subtraction of fields proposes it in `fix`. `a-b` stays a subtraction.
- `help` has topics for the constructs `when`, `each`, `repeat`, `while`, `steps`, `define` and `params`.
- `ls -l` and `ls -la` translate to a listing that selects `mode`, `owner`, `group`, `size`, `modified` and `name`; `list` adds `owner` and `group` when a later stage names them.
- Detection of the encoding no longer reads UTF-8 text with a few invalid
  bytes as `iso-8859-2` or another single-byte encoding. Content with a valid
  multi-byte UTF-8 sequence and invalid bytes is UTF-8, so `replace` and the
  other commands that change text fail with `E_ENCODING` at the first invalid
  byte and leave the file untouched, `convert encoding: "utf-8"` no longer
  encodes its valid characters a second time, and a file is never written in
  two encodings.
- Protected paths (critical): `remove`, `erase`, `move`, `rename` and `copy`
  refuse the root of a file system, the home directory of every
  account, the system directories (`/etc`, `/usr`, `/var`, `C:\Windows`, and the
  others listed in the page "Effect report"), the state directory and the
  journal directories with `E_INVALID_VALUE`, with `approve` and with
  `privilege: elevated`. The refusal has no `fix`, so a `fix` never repeats the
  call with `privilege: elevated` for such a path or for a directory tree that
  cannot be read. The shell commands `rm -rf /`, `rm -rf /*`, `rm -rf ~`,
  `rm -rf $HOME`, `rm -rf /etc` and `sudo rm -rf /` end with the same error
  instead of a translation to `remove`.
- `==` and `!=` between values of different type families are `E_TYPE`, like
  `<` and `>`, instead of a silent `false` and `true`: `size == 0`,
  `size != 0`, `1mb == 1000000` and `1h == 3600` no longer match or miss
  everything. A number is never converted to a `size` or a `duration`; the
  error names the literal with a unit (`size == 0b`). `null` keeps its rule.
- `summarize` refuses values of different type families in one field and a
  field of numbers written as text (as `parse` gives them) with `E_TYPE`,
  instead of `null` for `sum` and `average` and a comparison of texts for
  `min` and `max`. The new functions `int` and `number` convert such text:
  `select n: int(n) |> summarize n`.
- Integer arithmetic stays within ±(2^53 - 1), the range of an integer
  literal: a result outside it is `E_INVALID_VALUE` with the problem
  `overflow`, not an `int` that no literal can write.
- The plan of `remove` and `move` checks that the directories it changes can
  be written and fails with `E_PERMISSION` and the problem
  `parent_not_writable`, as the plan of `write` does, so that a preview does
  not announce a change the apply step refuses.
- The summary line of a shortened `read` counts the lines of the file; it no
  longer counts the header line of the result as one of them.
- `code.rename` in a pipeline renames a symbol once, however many input
  records name it, and `code.symbols` finds the language server of a project
  directory by its project file instead of reporting that no server is known.
- Language servers stop when their project root no longer exists, in addition
  to the idle time and the end of the Nurt process.
- A `run` that other stages depend on is no longer moved to the background
  after the default `wait`: a `run` in `steps`, `each`, `when`, `repeat`,
  `while` or a function, the check of `verify`, and a `run` followed by a stage
  of its pipeline or by another statement are waited for until the program
  ends. The next step no longer starts before the run ends and a check longer
  than `wait` no longer rolls the change back with `E_ROLLED_BACK`.
- The time limit of the call (`timeout`) ends the processes of a waited `run`
  with `E_TIMEOUT` before `steps` rolls its changes back, so no process
  changes files after the rollback.
- The files a `run` changes inside `steps` are recorded in the journal entry
  of `steps`, so one `undo` restores them, and no empty `run` entry follows.
- `each` that only reads returns the records of all its iterations, not
  only those of the last one.
- The header of a loop that changes files counts every path once, with
  its size before the first change and after the last one.
- A here-document written to a file (`cat > FILE <<'EOF' … EOF`, `<<EOF`,
  `<<-EOF`, `cat >> FILE`) is translated to `write` as the bash-migration guide
  states; its lines no longer reach the parser as separate statements, which
  answered `E_SYNTAX`. An unquoted delimiter whose text expands `$` is refused
  with the advice to quote the delimiter.
- `find … | xargs CMD` and `xargs -0 CMD` are translated to a named result and
  a `run` with `...@name.path` without a working directory, because the paths
  are given in full; a form without a translation names that form, and the
  messages no longer advise `cd … &&`, which the language does not have.
- `E_ONE_EFFECT` offers its `steps` block as a candidate with a reference, so
  `accept: c1` and the command-line form run it; before, the block had no
  reference and `accept` answered `E_EXPIRED_CANDIDATE`.
- The time of the entries of the journal no longer runs ahead of the clock of
  the system. The system clock of the engine gave its monotonic readings as
  the time since the start of the process, and the journal compared them with
  readings of other processes of the same boot, so a long-running process such
  as `nurt serve` moved the time of its entries forward by its own age
  whenever another process had written to the journal in between. The readings
  now count from the boot of the computer.
- `undo` and `redo` show the difference of the content they restore: every
  restored text file carries its hunks and the numbers of added and removed
  lines, and a binary or a large file carries the flag `binary` or
  `too_large_to_compare`. A file that an undo brings back after a removal is
  reported as `create`, not as `modify`.
- The tests of the engine no longer depend on the place of the target directory
  of the build: a test that writes in a temporary directory declares it as its
  project, so that the zone rule for the home directory outside the project does
  not turn the effect into `E_APPROVAL_REQUIRED` when the target directory lies
  under the home directory, as on the CI runners. The test of the stop of the
  space service and the test of the protected targets of `erase` use the journal
  directory name and the home directory of the host system. The helper of the
  tests of `nurt-proc` that only the Unix tests use is built on Unix only.
- Security: an effect in a pipeline argument (for example `run` in the `check:`
  of `verify`, or a write in the `from:` of `write`) no longer bypasses the
  approval of the call. It was planned and applied without the rule of the zones
  and without the thresholds of a large change, so a write in the home directory
  outside the project, an external or an irreversible effect or elevated rights
  ran without `E_APPROVAL_REQUIRED`, and its targets and bytes were not counted
  in the sum of the program. Such an effect is now judged like the effect stage
  of the main pipeline and counted in the same sum; without the approval it
  stops with `E_APPROVAL_REQUIRED` and changes nothing.
- The `bash-migration` guide and the bash translator no longer produce a
  program the interpreter rejects: a command used as a condition is translated
  to a `steps` block with `let r = run …` and `@r.exit_code`, because a `let`
  that binds a `run` is allowed only inside `steps`. The `E_ONE_EFFECT` of
  `let … = run …` now names that rule and proposes the `steps` block in `fix`.
- A regular expression that names a line break (`\n` or `\r`, outside a
  negated character class) now matches across lines in `search` and `replace`
  without `multiline: true`, as a literal pattern that contains a line break
  already did, instead of finding nothing.
- `query` takes the path first and the filter second, as the other commands do
  (`query "/srv/app/package.json" ".name"`); the filter-first form with
  `path:` is unchanged.
- `grep -o P F | sort | uniq -c`, with `| sort -rn` or `| sort -n` and
  `| head -N` after it, is translated to `search … only_matching: true`, `sort
  text`, `group by: text`, `sort count` and `first N`; `grep -o` now reports
  every match of a line, as `grep -o` does.
- A call option `save_to` that starts with an unexpanded variable or `~`, such
  as `$TMPDIR/out.json`, is refused with `E_PATH_RELATIVE` and a message that
  says variables are not expanded and any absolute path is accepted; `fix`
  names a file in the temporary directory of the host.
- The documentation of `environment` now says which environment the command
  lists under `nurt serve`: that of the server process, not of the client. The
  `nurt-rpc/1` protocol carries no client variables.
- A `.git` directory (any name of `run.track_ignore`) created by a program run
  with `run`, for example by `git init`, is recorded in the journal and `undo`
  removes it. Changes below such a name that existed before the run are still
  not recorded; the `ignored` note now says that `undo` does not revert them.
- The refusal `E_APPROVAL_REQUIRED` and its help no longer suggest a form that
  ends in `E_UNKNOWN_PARAM`: `approve: true` is an option of the call (the
  argument `approve` of the MCP tool, the request field, `--approve` in the
  command line), not a parameter written inside a program. A program that
  carries `approve` is refused with `E_UNKNOWN_PARAM` that names these forms and
  offers no program without it. The same error now names the remaining options
  of the call (`fields`, `budget_chars`, `timeout`, `session`, `script`,
  `privilege`, `as_user`, `approve`) when they are written as parameters.
- `undo … on_conflict: force` no longer restores the whole file from the
  snapshot and no longer deletes the later changes of other lines: in a text
  file that changed after the operation it undoes only the changes of the
  operation (a three-way merge of the content before, after and now). A later
  change of the same lines, a binary file, a file over 64 KiB and an entry
  written before this fix fail with `E_LOG_CONFLICT` and the list of
  overlapping lines in `overlaps`; the new value `on_conflict: restore`
  restores the whole file and the plan warns with `restores the whole file;
  removes later changes: N lines`. The plan and the preview of `undo id` show
  the hash of the file as it is on disk instead of the hash recorded after the
  operation.
- `write … mode: append` to a file whose last line has no line ending reports
  that line as changed (`lines +1 −1`) and not as a new one (`+1 −0`); the
  append stays raw and documented as such.
- `read` of a symbolic link to a missing target says that `path` is a symbolic
  link to `target`, which does not exist, and no longer offers the link itself
  as an accepted path.
- `copy` and `move` refuse to put a directory inside itself also when the
  destination is reached through a link to the directory, by comparing the
  canonical paths, and report `E_INVALID_VALUE` in the plan instead of the
  error of the operating system.
- A program that the catalog marks as an external, irreversible effect
  (`kill`, `pkill`, `killall`, `taskkill`, `Stop-Process`) needs an approval
  like any other such command; the plan of `run` now announces the effect.
- The corrections of `E_ASSERT` no longer raise `expect` to the number of
  matches found, and `edit` no longer offers that fix; only a fix that
  narrows the replacement is offered.
- `cp a b` is translated like `cp -r a b`, with `preserve: false`.
- A script that stops at an error names in that error the number of the
  statements that did not run and the lines of the first five of them
  (`skipped_statements`, `skipped_lines`).

### Known issues

- No macOS archive is published yet. The packages of the .NET and Java
  bindings and the VS Code extension are not published; the wheels of the
  Python binding are built as a workflow artifact and are not uploaded to a
  package index.
- No workflow runs the unit tests of the setup wizard for Windows. Only the
  tests of its job seal run, on Linux, in the workflow `packaging.yml`.

## [0.1.5] - 2026-11-30

### Added

- The note `low_space` (severity `warning`) reports a write that leaves less
  free space on its volume than the new key `space.warn_below` (default `1gib`;
  `0` turns it off); the write is applied and the note stays at the verbosity
  `quiet`. The check of the free space before a write now also covers `copy`
  (not a block clone) and `move` between volumes; `compress`, `decompress`,
  `archive.create`, `download` and `git.clone` cannot tell the size of their
  output in advance and are not checked.
- The call option `approve` (command line `--approve`) approves a change that
  reaches `scope.approve_targets` or `scope.approve_bytes`; a change that
  needs approval ends with the error `E_APPROVAL_REQUIRED` instead of
  `E_LIMIT`, and its `fix` repeats the same program. The thresholds apply to
  the sum of the effects of a program or script, not to each effect. `erase`
  keeps its own confirmation (`E_CONFIRM`).
- The preview of `trash.purge` returns the plan: the number of entries, the
  range of operation numbers and dates, the bytes freed, the division into the
  entries of the current session, of other sessions and of other accounts (also
  per session and per account), a sample of the oldest and of the largest
  entries, and the operations that can no longer be undone. The result of the
  release carries the same counters. The default selection is unchanged: it
  takes every entry of the selected volumes.
- `find` leaves the contents of version control directories (`.git`, `.hg`,
  `.svn`) out by default, so `find "**/*"` no longer lists the objects of a
  repository; the directory itself can still be a result. The parameter `vcs:
  true` walks them again, and a directory given as `path` is searched as any
  other.
- The note `nothing_matched` is made only for a command that selects targets
  and selected none. `suspend`, `resume`, `stop`, `trash.purge` and
  `git.fetch` act on something that is not a list of paths or records, and the
  report no longer says that nothing matched when they did their work.
- The setting `mcp.notify_jobs` (default `false`): the MCP server sends
  `job.started` and `job.finished` of a job that outlives its call to the
  connection that started it as `notifications/message` with the logger
  `nurt.job`, on stdio and on the HTTP session stream.
- `project.check` formats, builds, lints and tests a project in one call and
  returns one verdict (`check_run` and `check_step` records): the two lines of
  a pass, or the failed step with its first diagnostics, the skipped steps, the
  file with the full output and the call that runs the step again. The steps
  come from a table of rules per kind of project, `commands:` replaces a step,
  `since: last` reports the new and the fixed diagnostics, and a check that
  outlasts `wait` goes on as one job whose result is the same verdict.
- The website of Danaco Nurt (`website/`): the sources of
  `nurt.danaco-group.pl` in English and Polish, its components and the Polish
  translation of the documentation.
- The identity guidelines in `branding/guidelines/`: edition 0.1.1 of the
  production identity 1.0.0 and the earlier edition 0.1.0, with the scripts
  and the sources that write both PDFs byte for byte.
- The release workflow builds the macOS archives `nurt-<version>-<target>.tar.gz`
  and `nurt-lib-<version>-<target>.tar.gz` from the tag and adds them to
  `checksums.txt`.
- `next` is accepted as the last instruction of a script and gives the kept
  text of the preceding terminal.
- A path in a place of type `path` may be written without quotes.
- `insert … in` accepts a list of paths.
- `find` accepts a directory or a list of directories in `path`, searches them
  in the order given and reports an entry that several of them reach once.
- `rename` takes `on_missing` and walks a directory when it is given one.
- `history` takes the filter `agent`, which lists the operations of one
  session; a session identifies an agent.
- A previous content that the journal cannot keep in its own place is kept by a
  cascade of other places. When no place accepts it, the report carries a
  complete alert in the `detail` of the marker `irreversible`.
- `erase` removes files and directory trees permanently, without keeping them
  in the journal, to free disk space quickly. It has two steps: a call without
  `confirm` removes nothing and fails with the new error `E_CONFIRM`, which
  carries the counters, the largest entries, a confirmation token and the call
  to repeat; a call with the token removes the targets when they are
  unchanged. It refuses the root of a file system, a mount point, the home
  directory, system paths, the journal and state directories and relative
  paths, does not follow links, stays on one file system by default
  (`one_filesystem`) and removes what it can when single entries fail. The
  journal records only the operation, marked irreversible; `undo` of it
  refuses. `remove` does not change.
- `session` keeps the base directory, the environment variables and an
  activated virtual environment of a session between calls: `base` is the
  directory of relative paths and of `run` when a call gives none, `env` is
  merged into the environment of every program of the session, `venv` sets
  `VIRTUAL_ENV` and puts the directory of its programs first in `PATH`, and
  `reset` clears the state. The state of one session is not seen by another.
- `run` takes `shell` (`none`, `sh`, `bash`, `powershell`, `cmd`; default
  `none`): with a shell, `command` is one line of that shell, so a pipeline no
  longer needs a program list that starts the shell by hand.
- `run` takes `retry`, `retry_on`, `retry_codes` and `retry_delay`: a run that
  ends with a transient failure named by the table `nurt-transient-rules/1` is
  repeated; compiler errors and failed tests are never repeated. The result
  carries `attempts` and `retried`.
- `jobs` without an identifier takes `wait`, `until` (`any_finished`,
  `all_finished`, `output`) and `match`, and returns the jobs that ended. The
  limit of the wait is the setting `run.max_wait` (default `10m`); reaching it
  is a result, not an error.
- `jobs "<id>"` of a finished job returns the verdict, the diagnostics and the
  end of the output; of a running job, its last lines and its line of
  progress. `view: output` stays the full read.
- The event `job.finished` carries `summary`, one line with the state, the exit
  code and the count of diagnostics.
- `jobs` takes `all_sessions` and `label`; `history` takes `all_sessions`.
- A record `exec` or `job` with diagnostics is written as a verdict: the counts,
  up to ten lines `file:line:column code message`, the last lines of the output
  and the file that holds the whole output.
- The call option `budget_chars` cuts the text of a response on a line boundary
  and names the file with the whole text. The Rust builder and the Python, Go,
  Java and .NET bindings have the option.
- `read` writes a gutter of line numbers and takes `line_numbers`; the body of
  an HTTP response is shown as a block.
- A table whose paths share a directory writes that directory once, in a line
  `under <directory>`, and the paths relative to it.
- A change that does not fit the free space of its volume is refused before the
  first write with `E_NO_SPACE`, with `needed`, `available` and `missing`. The
  check covers the commands that declare the size of their result, among them
  `write`, `edit`, `copy`, `move`, `convert`, `patch` and `archive.extract`.
- The rule of the zones of risk (`scope.zones`, default `true`): below the
  thresholds a program changes the project and the temporary directory without
  approval; a write, removal or move outside them, and a command whose effect
  is external or irreversible, such as `git.push` and `trash.purge`, needs
  approval whatever its size. `scope.free_dirs` adds directories to the free
  zone. `erase` keeps its own confirmation with a token.
- Every refusal carries a ready program in `fix` or the accepted values in
  `expected`: `E_EXISTS` gives the program with `mode: overwrite`,
  `E_NOT_FOUND` gives the nearest existing entry or `parents: true`,
  `E_MISSING_PARAM` of an enumeration gives the safest value, and
  `E_UNKNOWN_FIELD` gives the program with the parameter that selects the
  record shape that has the field, as in `git.show … hunks: false`.
- An option of the call written as a parameter of a command (`limit`,
  `max_chars`, `save_to`, `format`, `verbosity` and the others) is refused with
  the name of the option and the program without it.
- A bare word in a place of text of a reading program (`help run`) is read as
  the text. The setting `correction.auto_accept` (`none`, `case_only`; default
  `none`) runs a program whose only correction is the letter case of a command
  name.
- The report lists in `defaulted` the parameters of a changing command that
  were left to a default that decides the effect, such as `mode` of `write`.
- `git.branch` and `git.tag` take `action`, as the other git commands with
  several operations do; the earlier parameters are still accepted.
- `git.resolve` settles the conflicts of a stopped `git.merge` or `git.rebase`
  for a whole file or hunk by hunk (`ours`, `theirs`, `both`, `base` or a given
  content), marks the file as resolved and names the next step.
- `git.review` has a built-in table of rules for secrets, markers of unfinished
  work and remains of conflicts, and no longer depends on a rule service; a
  found secret is shown by its prefix and length only.
- `git.show` takes `hunks`; `hunks: false` returns the commit records.
- `analyze.check` has three states, `passed`, `failed` and `incomplete`.
- `test.run`, `test.failed`, `analyze.check`, `analyze.format` and
  `project.check` report one line of progress while they run, with the count
  done, the time elapsed and an estimate taken from the earlier runs of the
  same command in the same project.
- The parameter `dedupe` of `run` and `jobs` takes `off`, `identical` and
  `numbers`.
- The settings `output.first_chars` (default 100000), the call option
  `max_chars: 0` for no limit, and `limit`.
- The probe of the journal volumes has a time limit: a network volume that does
  not answer is left out for the session with one warning, and a change whose
  target lies on it is refused with `volume_unavailable`.
- `recipe` keeps a program under a name and runs it again (`action: save`,
  `list`, `show`, `run`, `remove`), so the same pipeline is not composed anew
  for every task. A recipe lives in `.nurt.recipes.toml` of the project or in
  `recipes.toml` of the account (format `nurt-recipes/1`), takes the values of
  its `params` through `with`, and runs with the limits, approvals, journal
  and report of a program that the caller wrote. `save` and `remove` can be
  undone.
- `verify` as the last statement of a `steps` block or of a script checks all
  the steps before it as one transaction: the changes are one journal entry
  that one `undo` reverts, and a failed check or step rolls every change back
  with `E_ROLLED_BACK`, the cause and the difference of what was rolled back.
  Without `check`, `verify` runs the build, the linter and the tests of every
  project that holds a changed file; a step that could not run makes the
  result `incomplete`, which rolls back unless `allow_incomplete: true` is
  given.
- `session.changes` lists the net change of every file that the session
  changed: the count of operations, the lines added and removed, the sizes
  before and after, the kind of change and whether something outside the
  session changed the file since. `since`, `path`, `glob` and `agent` narrow
  the list, and `diff: true` gives one difference per file.
- `undo` takes `session: true` and `since: <operation or mark>` and reverts a
  whole session or a task as one journal entry that `redo` restores. The
  preview lists what returns to which state, the conflicts with later changes
  and the operations that cannot be reverted, with the reason. The operations
  of other sessions are never reverted by this scope.
- `session.mark` names a point of the session; a mark is accepted where an
  operation number is.
- `session.summary` writes what the session changed, per file and per symbol,
  as Markdown or JSON; the reasons come only from marks, labels, descriptions
  and commit messages.
- The operations of a running session stay undoable whatever their age and
  count; the limits of steps and of age apply to sessions that ended. A
  session ends after `journal.session_idle` without an operation (default
  `4h`). The limits of space do not change.
- `code.read` returns the definition of a symbol (`Type.method`, a function, a
  class) with its line range, and `code.edit` replaces, inserts before or
  after, or removes a definition by its name, so a change no longer needs the
  line numbers of the file. An unknown name gives the closest names, and a
  name with several definitions gives `E_AMBIGUOUS` with the candidates.

### Fixed

- `analyze.format` can be undone: the journal keeps the previous content of the
  formatted files and no longer holds an operation for the scratch copies that
  make the preview, so `undo` brings the files back as they were. The report
  names each file with its absolute path, as the other commands that change
  files do.
- The text of `test.list` is a table of the columns that matter (`id`,
  `framework`, `status`, `passed`, `failed`, `skipped`, `errors`, `duration`,
  `started`), so that the rows are in the first part of the answer. A table
  that would fill the budget of a response with its header leaves out its last
  columns until the first rows fit, names them, and `fields` brings them back.
- A request with `privilege: elevated` runs with the state directory of the
  account that sent it, instead of failing with "background jobs need a state
  directory"; what the elevated process writes there is given back to the
  account, so the account can keep working with it.
- `find` no longer returns the directory it searches as a result, except with
  `depth: 0`; `limit` written as a parameter of a command that has none is
  reported with the call option it is and the program without it.
- A text with an unknown escape that a place of type `regex` reads as a regular
  expression (`name ~ "\d+"`) is the one reading of that place, so a program
  that changes the world no longer answers `E_AMBIGUOUS` with a candidate that
  fails with `E_TYPE`.
- A selected or explicitly sized text, such as a read of an explicit range, is
  given whole and no longer cut to `output.first_chars`. The records of the
  effect, of errors and of diagnostics are not shortened, and finite listings
  (`disks`, `processes`, `jobs`, `info`, `help`) are given whole; only the
  readers of bulk content are paginated.
- Corrections that changed nothing no longer appear in the report.
- A session started from a pipe starts in the current directory.
- The installer tests no longer read the account registry of the machine they
  run on.
- `rename` reports an error when no target matches, and walks a directory.
- A bind error now reports the error of the program, not of its path.

- An operation no longer runs without its journal entry when another state
  directory that shares the journal of the volume takes the same operation
  number at the same moment. The operation that lost the race waited for the
  lock of the entry, which the other operation holds until it ends, and after
  the lock timeout of 5 s made the change without the journal and reported it
  as `irreversible: TrashError`. A lock of the entry that stays held now
  counts as a number another process has claimed: the operation takes a new
  number and tries again, up to eight times, as it already did when it found
  the marker of the number. State directories share the journal of a volume
  when accounts of the system work on one volume, or when processes of one
  account run with different `state.dir` or `XDG_STATE_HOME`.
- The workflow `integrations-containers.yml` no longer stops at the check of
  `checksums.txt`: the check listed the `nurt-lib-<version>-*-musl` archives,
  which the job does not download, and the images of release 0.1.3 were not
  published. The check takes the lines of `nurt-<version>-*` only.
- The workflow `bindings-python.yml` compared the docstring of
  `src/nurt/_version.py` with the tag of the release, so the job `wheels`
  failed for release 0.1.3. It reads `__version__`.
- `docs/architecture/crate-graph.md` listed `nurt-programs`, `nurt-tooldef`,
  `nurt-docgen`, `nurt-crashfs` and `nurt` as reserved crates that are not in
  the workspace, and left them, `nurt-node`, `nurt-git-difftest` and
  `jaq-json` out of the table of layers. The page now agrees with
  `tables/crate-graph.toml`. The PowerShell guide no longer says that the
  elevation service arrives in 0.1.2.
- `run` no longer collapses lines that differ only in numbers: the default
  `dedupe` collapses consecutive lines that are identical character for
  character. `item 1`, `item 2`, `item 3` were written as `item 1 (×3)`, which
  hid data. The grouping by numbers is the explicit mode `numbers`, which
  writes the first and the last line of a group.
- A conflict of `git.merge` or `git.rebase` leaves the repository in the
  stopped state, with `MERGE_HEAD` or the rebase directory, the conflict
  markers and the unmerged entries, so that `continue` and `abort` work. The
  executor rolled the transaction back on every error and left a clean tree.
- `analyze.check` no longer returns `passed true` when a requested check did
  not run, for example without a tool for it; the result is `incomplete`, and
  `passed` is false.
- `git.fetch` and `git.pull` that change nothing report `unchanged` and no
  longer `nothing_matched` or `irreversible: remote_ref_updated`.
- A request with a hung network volume in `volumes.json` no longer blocks the
  start of the engine or the first call.
- `write` keeps a carriage return of its text; `edit` without `expect` or
  `occurrence` requires exactly one match and fails with `E_ASSERT` and ready
  fixes otherwise; `replace` warns with `many_per_file`; a preview checks that
  the target can be written; `if_match` compares the SHA-256 of the content.
- A failed report no longer lists the changes that were only planned, and the
  verbosity `quiet` drops notes of the severity `info`; `quiet_on_success`
  drops the informational notes of a run that ended with exit code 0.
- `jobs` and `history` list the jobs and operations of the current session by
  default; the records of other sessions do not name their output files.
- `jobs … action: stop` reports one consistent state, and `jobs "<id>" |> retry`
  creates the job in the calling session and names the job it repeats.
- The cells of `parse` and `split` are addressed as fields (`group "level"`),
  and `parse` reads a `content` record of `read` line by line.
- The change report of `run` folds the files below one directory into one line
  and says that the changes were observed in a directory while the program
  ran; changes that the journal records for other sessions are left out and
  counted.
- A read of a whole file, a finite listing and a selected range are given
  whole; the first part of a response was about 500 characters.
- A script reports its pipelines in the order of the source, each with its own
  operation; `next` as the last instruction of a script gives the kept text.
- `run` shows the error stream of a failed program, reports a timeout as one
  flat error, and its default time limit is unlimited: after `wait` the
  program continues as a job and is not interrupted.
- The note of `attributes` names the values before and after the change.
- The unknown-name errors of the Polish messages name the missing thing, and
  one answer of `help` under `language: pl` is in one language.
- A path with a backslash is read as a path on a Windows host, and `\u`
  without a brace is an unknown escape, not a broken Unicode escape.
- The test of the MCP HTTP transport expects status 400 for an empty body and
  for a batch.
- `code.rename` finds the root of the project by the marker list of the
  language servers, then by the top Python package and the base directory of
  the call, so a rename through a language server covers the whole project
  and not the directory of the file. When no root is found the plan carries
  the note `rename_incomplete`, which names the directory searched and says
  to give `root` or `paths`.
- `run` no longer reads the whole journal to find its newest entry when it
  starts to watch for changes: the number comes from the names of the
  entries. On a volume whose journal holds many entries of other accounts a
  run took seconds for that alone.
- An entry that expires or is reclaimed takes its lock file with it; every
  such entry left one file in the `lock` directory of the journal for good.
- A script that ends with `verify` is one transaction: the correction policy
  compares the pipelines of `steps` blocks and of verified scripts, `verify`
  without a check passes the effect on within its stage, and `code.edit`
  addresses its target by the index it was given.
- An error is said once, in one line with its code, place, message and fix.
  The output of `run` is written below the verdict line at the verbosity
  `normal`; the metadata of the process belong to `detailed`, and a notable
  item that the verdict line already states is not repeated.
- The idle time of a session is measured by the age of its newest entry, a
  previewed `undo since:` or `undo session:` lists its effects, `session.mark`
  reports no target count, and the reports of `undo` and `redo` carry the
  number of their entry. `session.changes` and `session.summary` write their
  rows compactly, with directories relative to `base`.
- The history of an account no longer reads the entries of other accounts in
  a shared volume journal whole: such an entry is dropped after its manifest.
- `trash.limits` describes the limits a call set instead of reporting that
  nothing matched, and `session.changes diff: true` writes one block of
  differences.
- A volume whose mount point the account cannot write gets its journal in
  the highest writable ancestor of the changed path, so a write there is no
  longer reported as `irreversible: trash_inactive`.
- An elevated operation on a volume whose mount point only the administrator
  can write keeps its entry: the elevated process creates the journal
  directory of the account at the mount point and gives it to the account, so
  `undo N` restores the target through the backend. A directory below the
  mount point or one that other users can write is never used.
- Every engine refusal gives one program as its fix or the list of expected
  values; the fix of a job given to `stop` and of a quoted enum is named.
- `jobs "<id>"` gives the output of the job and the file of the full output,
  `test.run` gives the cause of a failure first, an approval says
  `next: approve: true`, the first lines of `recipe`, `git.review`,
  `analyze.check` and `git.commit` carry their counts, and the default columns
  of a table depend on the kind of its rows.
- `git.fetch`, `git.pull` and `jobs stop` of a job of the own session are
  judged by what they reach and need no approval in the free zone.
- The write mode of `analyze.format` runs the formatter of the tool
  (`rustfmt` for Rust) instead of the check program; a failure names the
  program, its exit code and the first line of its output.
- `code.symbols source: lsp` passes the language to the language server, and
  the completeness check of `code.rename` skips `target`, `build` and `dist`.
- The expiry pass removes the lock files that belong to no entry, at most 512
  per volume in one pass and only when no process holds them, and
  `trash.purge` removes every such file on the volumes it selects. Journals
  written by earlier releases kept one such file for every reclaimed entry.
- A merge or rebase stopped by conflicts is a `DECISION` with the number of
  conflicts and the next program (`git.resolve "<repo>" action: list`); its
  files are listed once with their hunks, a continued merge reports
  `merged <commit>` instead of `nothing matched`, and the record `git` is
  shown at the verbosity `detailed`.
- `copy` and `move` that replace an existing destination report
  `overwrote_existing` with the size of the replaced content, as `write`
  does; the default `on_conflict: overwrite` is unchanged and `undo` restores
  the previous content. A failed program no longer lists `defaulted`
  parameters.
- `nurt script <file>` prints exactly one result per pipeline, in source
  order, and no result of the program itself.
- `list "." depth: 2` draws a subdirectory once.
- The counters of the first line of a tree (`find "<dir>" "*"`, `list view:
  tree`) match the page: `matched` is the number of hits and `shown` the
  number of entries drawn, the directories above the hits included.
- `run [...] background: true` reports the state known when the call
  returns: a program that ends within 75 ms is reported with its exit code,
  and its job is final in the job table before the call returns.
- The command line starts the detached supervisor of `spec/supervisor.md`
  (the hidden subcommand `job-host`), so a run that outlives its `wait` goes
  on as a job after the command line exits instead of ending as `lost`, and
  the second `test.run` of a project shows the estimate of its time.
  `nurt serve` and `nurt mcp` keep supervising their runs themselves.
- The first line of `code.rename` names the engine that made the changes:
  `engine lsp`, `engine syntax`, or both with their counts.
- The first line of the preview of `git.commit` counts the files that the
  commit records; the files inside `.git` stay in the journal and in
  `changes`.
- The expiry review at the start of a program runs at most once a minute
  unless the account made an operation, the retention settings changed or
  the machine was restarted, and it reads only the manifest of an entry of
  another account: `nurt 'pwd'` on a volume whose shared journal holds
  3 300 entries of other accounts starts in 38 ms instead of 275 ms. The
  space service, `trash.purge`, `trash.limits` and `trash.pin` still
  enforce every limit; an entry can outlive its age limit by at most that
  minute.
- A truncation, a shorter text or another rewrite that makes an existing file
  no larger runs on a volume without room: the content is written into the
  file itself after its previous content was kept, instead of ending with
  `E_NO_SPACE`. The removal of a target kept by moving it and the replacement
  of the destination of a rename no longer stop when the journal entry has no
  room; the content is kept through the cascade of preservation. A change
  that makes a file larger than the room of its own volume still fails with
  `E_NO_SPACE`, before anything changed.
- The barrier directories of the change detection of `run` lie in the
  private directory `nurt-track-barriers` of the account, and every watch
  removes up to 64 of them that are older than a day, so a run stopped by a
  signal no longer leaves its directory behind for good.
- With `language: pl`, `help commands`, `help <command>` and `help group:`
  answer in Polish throughout (descriptions, labels, effect, errors) instead
  of English after a Polish notice; the Polish pages of the commands are
  embedded into the help.
- A start of the program no longer lists the holders of the lock of a live
  journal entry, which scanned `/proc/<pid>/fd` of every process of the
  machine at each start while an entry of another account was in progress.
- An in-place write of the last step of the cascade that stops half way is
  rolled back into the same file, so a second name or an open handle of the
  target sees the previous content again.

### Security

- The setup wizard for Windows checks the job file of the elevated worker.
  For an installation for all users the wizard writes `job.json` to a folder
  below the temporary folder of the user, which every process of the user can
  write to, and the worker with administrator rights read it without a check.
  The wizard now passes the SHA-256 sum of the file in `--job-sha256`; the
  worker reads the file once, compares the sum of the bytes it read and parses
  those bytes. A different file, a missing sum or a sum that is not 64
  hexadecimal digits end the worker with exit code 1 before it changes
  anything. Releases up to 0.1.3 do not check the file. `nurt elevated-exec`
  reads its request from the standard input and not from a file.

### Changed

- The parameter `mode` of `write` is optional and defaults to `auto`: a missing
  file is created and an existing one is replaced, with the warning
  `overwrote_existing`, the count of replaced bytes and the operation to undo
  in the first line. `mode: create` still fails with `E_EXISTS` when the file
  exists. Programs that relied on the missing parameter to get
  `E_MISSING_PARAM` need another command.
- The first line of every text result is the verdict: `OK`, `ERROR` or
  `DECISION`, followed by the command, the effect in short, the codes of the
  warnings and, when there is something to do, the next step. The three words
  are not translated. A result of the formats `text`, `markdown` and `compact`
  written by release 0.1.3 started with the line `op <n>  <command>  <status>`.
  The JSON form gains the field `verdict` and keeps its other fields.
- After the verdict a result gives the data that decide first, such as the
  failed tests of `test.run` with their messages and places, and the counters
  and metadata after them.
- With the call option `base`, the paths of a text result that lie under it
  are written relative to it; the JSON form keeps absolute paths.
- `erase` is a command and no longer a synonym of `remove` for the correction
  of names: `erase "/a"` was corrected to `remove "/a"`, and now it names the
  permanent removal and asks for a confirmation. `rm`, `del`, `delete`,
  `unlink`, `ri`, `rd` and `rmdir` still correct to `remove`.
- The jobs that publish packages of the bindings and of the integrations run
  only when the release can supply what they need: `pack` of the .NET
  binding and `package` of the Java binding need `NURT_NATIVE_BINDINGS` set to
  `true` (the releases carry no macOS archive, and the musl library archive has
  no shared library), and `publish` of the VS Code extension needs
  `VSCODE_PUBLISH` set to `true` (the marketplace tokens were rejected in
  0.1.1 to 0.1.3). A skipped job leaves no failed run of the release. The
  table of the states is in `packaging/README.md`.
- The start of the engine no longer calibrates the cost model of the journal
  volumes, which created and removed 2000 files on every start and so on
  every call of the command line. A volume is calibrated once, before the
  first reclaim of space on it.

### Known issues

- No macOS archive is published yet. The packages of the .NET and Java
  bindings and the VS Code extension are not published until the conditions
  in `Changed` hold; the wheels of the Python binding are built as a workflow
  artifact and are not uploaded to a package index.
- No workflow runs the unit tests of the setup wizard for Windows. Only the
  tests of its job seal run, on Linux, in the workflow `packaging.yml`.

## [0.1.3] - 2026-11-29

### Added

- Key `output.first_chars` (default `500`): characters of a part of the text
  of a response; `0` is no limit. `next` reads the further parts of a text:
  `next`, `next 200` (a part of 200 characters) and `next all` (the whole
  rest).
- Interactive session: the session on a terminal has a base directory, the
  directory from which the program was started. The prompt shows it
  (`nurt /srv/app>`), and every program typed in the session runs with it as
  the call parameter `base`, so relative paths work as in other shells. The
  session word `cd` changes it; `cd` alone writes it. The language still has
  no current directory: the journal records absolute paths, and a call outside
  a session needs an absolute path or `base`.
- An error about the form of the call of a command (`E_UNKNOWN_PARAM`,
  `E_UNKNOWN_VALUE`, `E_MISSING_PARAM`, `E_PARAM_CONFLICT`, `E_TYPE`,
  `E_ARITY`, `E_INVALID_VALUE`) that names the command as its help topic
  carries the signature of the command in `details.usage`. The text of the
  response writes it as the line `usage` after the line `help`, for example
  `usage first COUNT*`. A caller sees the form of the command without a
  further call of `help`. The named parameters have their defaults or values
  when the line has at most 300 characters, else their names alone; the
  longest signature, that of `search`, has 304 characters.

### Changed

- The answer of `help` and every other result that is one text value is
  written in the format `text` as the lines of that text, without the column
  name `value` and without `\n` in place of the line breaks.
- The text of a response no longer lists the resolution of a relative path
  against the call parameter `base` (correction `L23`), and leaves the line
  `ran` out when the program has no other correction. The text wrote the
  absolute path of a record three times: in the line of the correction, in
  `ran` and in the result. The records and the targets of a change name
  absolute paths as before. Measured below a base directory of 76 characters:
  the lines
  before the result of `read "a.txt"` had 218 characters and those of a
  `read` of two paths 426, so that the first part of the response ended
  before the content of the files. Verbosity `detailed` and the formats
  `json`, `compact` and `markdown` show every correction and `ran`; the
  report is unchanged.
- One record with more than eight fields to show, such as the result of
  `info` for one file, is written in the format `text` as one line per field
  (`size  13b`) instead of a table of two long lines. The first part of the
  shortened response of `info` held the row of the 25 field names and no
  value; it holds the values now.
- The text of a response in the formats `text`, `markdown` and `compact` is
  given in parts of `output.first_chars` characters. A text of up to a part
  and half of it (750 characters with the default) is given whole, because a
  cut would add the summary line and one more call. A longer text is cut at
  the end of the last line that fits in the part, when that line ends in the
  second half of the part, and else between two characters; it ends with a
  summary line, for example
  `[466 of 1025 chars, 12 of 26 lines; next part: next, the rest: next all]`.
  `next` gives the next part, or the whole rest when the rest has up to a
  part and half of it, and `next all` the whole rest. When the response
  also left lines or records out, `next` gives them after the text. The format
  `json` gives the report whole. A call of `next` that is followed by further
  stages (`next |> filter ...`) reads records and passes over the rest of a
  text. A program of several pipelines is one response: the texts of its
  pipelines are one text, given in parts.
- The text of `read`, `lines` and of a document key shows what was read
  first. `read` of one file writes the content as its lines, below the header
  line, without a table and without the path that the call named. A content
  that does not end with a line ending is followed by the line
  `[no line ending at the end]`, a content of no characters is the line
  `[empty]`, and a content read by a later stage (`find ... |> read`) has the
  line `path  <path>` above it. The table of `read` of several files has the
  columns `path`, `text`, `lines` and `size`, the table of `lines` the columns
  `path`, `no` and `text`, and the
  table of a document key `path`, `key`, `value`, `value_type` and `line`.
  The fields that describe the file (`etag`, `encoding`, `bom`,
  `line_ending`, byte ranges) appear with `verbosity: detailed`, when
  `fields` names them, and in the format `json`. A record without `text` or
  `value` (an image, a binary file) keeps all its fields. Measured on files
  below a directory path of 76 characters: `read` of a file of 6 bytes 524 to
  32 characters, `read` of 13 lines (520 bytes) 1585 to 546, `read` of 40
  lines (1600 bytes) 3801 to 1625, of which the first response gives 539.
  Measured below a directory path of 80 characters: `lines` of 40 lines 7329
  to 885, a document key 578 to 226.
- A path that all rows of a table share is written once above the table
  (`path  /srv/app/notes.txt`) instead of in every row.
- The columns of a table are aligned up to 32 characters of width. A longer
  cell is written whole and no longer widens the header and the other rows
  with spaces.
- The field `unit` of `continuation` has the further value `chars`.

### Fixed

- A Windows path in quotes for a parameter that takes a list of paths. A
  text with backslashes in a place of a path (`"C:\proj\a.txt"`) is read as
  that path and the correction is shown. This held for a parameter of the
  type `path` only: `list "C:\proj"` ran, and `read "C:\proj\a.txt"` was the
  error `E_ESCAPE`, because `path` of `read` is `list<path>`. The catalog has
  31 parameters of that type, 11 of them in the group `core` (`read`,
  `search`, `info` and others). A text written for a list is its one
  element, and its escapes are now read at the place of the element type.
  A program that changes something still gets `E_AMBIGUOUS` with the
  corrected program.
- A path written with backslashes that starts with `..\` is read as a
  Windows path, as one that starts with a drive letter, `\\` or `.\` already
  was: `read "..\a.txt"` runs as `read r"..\a.txt"` and the correction is
  shown, where it was the error `E_ESCAPE` before. A session on Windows shows
  its base directory with backslashes, so such a path is the form a user
  types.
- `nurt-bench run --condition nurt` starts a run with `nurt serve`. The
  client sent `describe` with the parameters `layer` and `name`, which the
  serve protocol refuses (`-32602`), and read the description where the
  server does not give it; the condition `nurt-groups` loaded no description
  of a group. The client sends `subject` and `language`, reads
  `description.text`, and takes the groups of a program from the bound tree
  of the check document.

### Known issues

- No macOS archive is published for this release. The code for macOS passes
  `cargo check` and the tests of the continuous integration on the macOS runner.
- The known issues of release 0.1.2 apply to this release.
- Journal entry race (releases 0.1.1, 0.1.2 and 0.1.3). Two processes whose
  state directories share the journal of one volume can take the same
  operation number at the same moment. The process that loses waits for the
  lock of the entry, which the other process holds until its operation ends;
  when that takes longer than the lock timeout of 5 s, the loser makes the
  change without a journal entry and reports it as `irreversible:
  TrashError`. That change has no entry in `history` and `undo` cannot
  reverse it. State directories share the journal of a volume when accounts
  of the system work on one volume, or when processes of one account run with
  different `state.dir` or `XDG_STATE_HOME`; one process, or processes that
  share one state directory, are not affected. The report of the affected
  operation names the loss, so a caller sees it. Fixed in 0.1.5; see
  [0.1.5].

## [0.1.2] - 2026-11-28

### Added

- Windows setup wizard: the release publishes `nurt-<version>-<target>-setup.exe`
  for `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc`, one file that
  carries the program archive. The window is drawn by the program (English,
  without a web runtime) and guides through the requirements, the license, the
  scope (current user or all users) and the integration (`PATH`, shortcuts,
  Windows Terminal profile, PowerShell completion, first `nurt.toml`). Every
  change is written to the journal `setup-journal.jsonl`; Repair, Update and
  Undo (`uninstall.exe`, "Installed apps") reverse it, and `/S` with
  `--scope`, `--dir` and further switches installs without a window.
- `tools/release/build-release.sh` builds the setup wizard of each Windows
  target after the archive is packed and lists it in `checksums.txt`
  (`--no-setup` skips it). The option `--codesign <p12-file> <password-file>`
  signs `nurt.exe` and the setup files with Authenticode.

### Fixed

- Git: a tracked file changed in the second in which the index was written,
  without a change of its size, was no longer reported after a command of
  `nurt` rewrote the index (`git.commit`, `git.stage`, `git.reset`,
  `git.switch`, `git.merge`, `git.restore`, `git.stash`, `git.pull`,
  `git.rebase`): `git status` and `git diff` showed nothing, and `git add -A`
  and `git commit -a` left the change out. The index keeps the statistics of
  such a file from before the change, and `git` compares its content only as
  long as the index file is not younger than the entry. Before `nurt` writes
  an index it now compares these files by content and stores size 0 for an
  entry whose file differs, as `git` does, so every later reader compares the
  content. The releases 0.1.0 and 0.1.1 have the defect.
- Git: `git.commit` read the content of a file and took its statistics
  afterwards. A file that another program changed between the two steps was
  recorded in the index with the statistics of the changed file and the
  content from before the change, so `git` did not report the change. The
  statistics are now taken before the content, as `git` takes them.
- The start banner of an interactive session no longer touches the left edge of
  the terminal: as in the brand book, it stands three columns from the edge with
  one empty line above and below it.
- In the console of Windows that is not Windows Terminal (the window that opens
  from the Start menu without the profile), `nurt` turns on the processing of
  the escape sequences at the start, so the colours and the banner are drawn
  instead of being printed as `←[38;2;…m`; the console that processes them gets
  the drawing in half blocks.
- The setup wizard of Windows no longer copies the offline documentation (about
  200 HTML pages) by default: the option "Install the offline documentation" is
  off until the user switches it on. The silent mode still installs it unless
  `--no-docs` is given.
- `nurt migrate`, `script`, `run`, `check` and `fmt` read a file saved as UTF-16
  with a byte order mark (the form in which Windows PowerShell and the
  redirection of its output write a file); before, such a file ended with
  "stream did not contain valid UTF-8".
- The configuration files (`nurt.toml`, `.nurt.toml` and the file of
  `NURT_CONFIG`) are read when they start with a UTF-8 byte order mark or are
  saved as UTF-16 with a byte order mark, as Windows editors and Windows
  PowerShell 5.1 save them; before, every command failed with an error about
  the configuration file.
- When the line editor of `nurt repl` stops because of an error, the session
  reports the error on the error output and continues with plain line input,
  without editing, completion and history, instead of ending without a word.
  Before, a terminal that the line editor cannot use ended the session at its
  first prompt; started from the shortcut, the window closed at once.
- The application manifest embedded in `nurt.exe` no longer carries comments:
  the template had the footer comments after the closing element of the root,
  a form that the loader of Windows may refuse for the manifest of an
  executable (the message is "the application has failed to start because its
  side-by-side configuration is incorrect"). The footer of the template stands
  inside the root, as in the manifest of the setup wizard, and the build
  removes every comment from the embedded copy.
- A failure of the journal at the start no longer ends the program. When the
  recovery of the journal fails (an entry that cannot be recovered, a journal
  directory that cannot be read), the program starts as the documentation of
  the journal describes: programs that only read run, and a program that
  changes files runs without preserving the previous content and reports the
  change as irreversible. The entries that could not be recovered are retried
  at the next start. The interactive session writes the error of the journal
  and the advice `nurt journal salvage <volume>` below its banner, and `nurt
  doctor` reports the journal as unavailable with the same error; both list the
  causes that the journal recorded for the entries, at most five. Before, every
  command that used the engine ended with `cannot assemble the journal` at
  every start.
- Search and replace with a regular expression no longer take time quadratic in
  the number of matches on one line: the bounds of the line of a match are
  derived from the match instead of being searched again from the start of the
  line. 20 000 matches on a line of 60 000 bytes are replaced in about 0.1 s
  instead of 2.5 s.
- macOS: the journal is active for the paths of the data volume. The mount point
  of the data volume (`/System/Volumes/Data`) does not prefix the paths of the
  firmlinked directories, so no directory of the volume qualified as a journal
  anchor and every operation ran without a journal; the volume now reports the
  mount point that holds its paths.
- macOS: `max_memory` no longer makes every start of a program fail with
  `EINVAL`. The limit of the address space (`RLIMIT_AS`) is applied on Linux
  only; on macOS the resident memory is measured, as documented.
- macOS: the member list of a group is read without assuming the alignment of
  `gr_mem`, which removes undefined behavior when the groups of an account are
  listed.
- macOS: suspending, resuming and stopping a program whose process group has
  ended no longer fail with `EPERM` ("cannot signal the program"); macOS
  answers `EPERM` instead of `ESRCH` for such a group.
- Windows targets can be built with a clang outside `/usr/bin`:
  `NURT_MSVC_CLANG` names the clang of the MSVC wrappers of the release build.
- Variant C: a program with a sub-pipeline in the condition of `when` or
  `while`, in the source of `each` or in the options of a loop is printed with
  the names of its arguments; before, printing failed with "variant C has no
  positional arguments".
- Variant C: a `bool` parameter written as a bare word (`sysctl.set "key" "1"
  persistent`, `remove preview`) is printed as `persistent=true`; before, the
  word was counted as a positional argument and printing failed. This applies
  to the format request of the engine and to the examples of the help.
- The guide "Administration" showed a `steps` example that the language
  rejects (`assert` at the start of a pipeline); the example now pipes `run`
  into `assert exit_code: 0`.
- `nurt check` (and the `check` request of the engine) no longer rejects a
  valid program whose argument is a duration, a size, a regular expression, an
  instant with a zone or a map of literals, for example `sleep 500ms`,
  `parse /(?<key>\w+)/` or `trash.limits age: 5m`. The static check passed
  such literals to the command as expressions, so the command reported a
  missing or mistyped value that the run accepted.
- `nurt check` no longer rejects a command whose argument is computed before
  the stage runs: a parameter of a function (`define rotate(keep: int) { find
  "/var/log" |> skip @keep }`), a named result or a call such as
  `undo file: "/home/user/a.go" since: ago(1h)`. The static check of such a
  stage leaves the verdict on its arguments to the run.
- Documentation: 24 examples that the language rejects are corrected, among
  them `git.log` (`since: ago(30d)`), `test.failed` and `test.show` (the run
  identifier is a text), the enum lists of `analyze.check`, `git.review`,
  `code.profile` and `find` (values without quotes), `run` without `cwd`,
  `write` without `mode`, `undo paths:` without the operation, and `sort` with
  `order: desc`.
- The fields that `program.find`, `program.describe`, `program.search` and
  `program.catalog` add to their records (`version_source`, `alias_of`,
  `guide_sections`, `guide_etag`, `requested`, `alias_kind`, `query` and the
  others of the command pages) are declared as optional fields by the record
  kinds `program_card`, `program_location` and `program_category`, so `select`,
  `filter`, `sort` and `evaluate` accept them; the examples of the command
  pages no longer fail with `E_UNKNOWN_FIELD`. The same holds for the fields
  `baseline`, `regressions`, `fixed` and `slowest` of `test_run`, `similarity`
  of `change` and `return_value` of `effect`, which `test.run`, `git.diff` and
  `windows.cim` set on their records. The values and the order of the fields in
  the result are unchanged.
- A start of `nurt` no longer ends with `E_IN_USE` ("cannot assemble the
  journal") while another process keeps the lock of a journal entry that is
  due to expire, for example while it reclaims the same entry. The expiry pass
  of the start leaves such an entry to its holder or to the next pass.
  `trash.purge`, `trash.limits` and the reclaim for space still report
  `E_IN_USE`.
- macOS: the change tracking of `nurt-proc` waits for the delivery of the
  events of FSEvents before it reads them. The wait ended after 50 ms of
  silence even when no event had arrived, so under load the changes below
  `.git/` and new files were not reported although the result was marked as
  tracked by events; the wait now confirms the delivery with a barrier file.
- The service accepts a connection whose peer has already closed. On macOS
  setting the write timeout of such a socket fails with `EINVAL`, and the accept
  loop treated that as an accept error and waited 100 ms before the next
  connection. A client that polls every few milliseconds and gives up after
  50 ms, such as the liveness check of the journal, produced closed connections
  faster than the loop removed them, so every ping timed out. The write timeout
  is now best effort.
- The engine opens when the extension directory cannot be listed or the
  WebAssembly host cannot start; the extensions are left out instead of ending
  the start of the program.
- On Windows, the recursive removal enters the directory placeholders of cloud
  providers (OneDrive files on demand) and removes them entry by entry; links,
  junctions and network links of a distributed file system are still removed
  themselves and never entered.
- The manifest of an extension is read in UTF-8 with or without a byte order
  mark and in UTF-16 with one, which is how Windows PowerShell 5.1 and Notepad
  write a file.
- `nurt ast --to cbor` refuses to write the binary output to a terminal.
- The setup counts the space for the files that it installs: without the
  documentation, not for the whole archive.
- The setup asks for confirmation before it undoes a setup that finished in
  the same window.
- The shortcut that starts the program in Windows Terminal is made only when
  `wt.exe` exists, and not for an installation for all users, because the
  launcher is the alias of the account that runs the setup.
- Setup: the shortcut of the Windows Terminal profile and the start of the
  program at the end of the wizard named only the profile (`wt.exe -p "Danaco
  Nurt"`). Windows Terminal opens its default profile when it does not know
  the named one, so a Windows Terminal that was open before the setup wrote
  the profile, or one whose profile was removed, opened another shell and
  `nurt` did not start. Both now pass `nurt.exe` as the command line of the
  tab besides the profile, and the end of the wizard opens a console window
  when Windows Terminal cannot be started. An installation folder with `;`
  in its path, which Windows Terminal reads as the separator of its commands,
  gets the shortcut that starts `nurt.exe` itself.
- Setup: a `Path` of the user or of the machine that is stored as `REG_SZ`
  keeps that type when the folder of `nurt.exe` is added or removed; before,
  the value was rewritten as `REG_EXPAND_SZ`, which makes Windows expand a
  `%NAME%` that was a literal text.
- The documentation of the command line explains how to quote a text of the
  language in PowerShell.

### Changed

- The archive `nurt-lib` of the musl targets is about four times smaller: the
  static library `libnurt.a` no longer holds the debug information and the LLVM
  bitcode that rustc embeds for link-time optimization. The library shrinks from
  811 MB to 298 MB and the archive of `x86_64-unknown-linux-musl` from 235 MB to
  63 MB. The exported functions are unchanged and a C program still links with
  the library.
- Unix: the window in which the account could swap a directory of its own
  journal for a link is closed in the descriptor mode of the journal of an
  account that an elevated process writes (macOS, `doas` and `sudo` there).
  Reading, listing, moving, linking, locking and removing now name the entry
  relative to the descriptor of its checked directory (`openat` with
  `O_NOFOLLOW`, `fstatat`, `renameat`, `linkat`, `unlinkat`) instead of
  walking the path again after the check, as creating files already did. The
  change of metadata (`set_meta`, `restore_meta`: owner, mode, times, extended
  attributes), `truncate`, `create_node` and in-place writes use the same
  descriptor, so an elevated write, `undo` and `redo` of a file below the state
  directory of the account keep its mode and extended attributes. A call
  without such a form (`replace_with_backup`, `clone_file` between two paths of
  the account, alternate streams) is refused instead of falling back to a path;
  the journal copies the bytes when a clone is refused and never asks for
  `replace_with_backup` on Unix.
- Conformance: the binding cases `conformance/bindings/api.json` agree with the
  specification and with `nurt serve`. Against the engine 12 of the 23 cases
  passed before; all 23 pass now in Python and Node, and 22 in Go (`start.cancel`
  fails because the Go binding reports the answer to a cancelled run as a call
  error). The cases state the tree version `1.1`, the member `operations` of
  `history`, the members `formats` and `features` of `info`, the member `ran` of
  `correct`, the canonical text of `print` with its final line feed, absolute
  fixtures for `check` and for the cursor of `run`, and the error `E_SYNTAX` for
  a program that ends after a pipe.
- Conformance: the fake server answers `correct` with `ast` and `ran`, and
  `info` with `version`, `formats` and `features`, as the engine does, instead
  of `program` and `name`, `language`. The binding cases pass against it in
  Python, Node, Go, .NET and Java.
- Conformance: `conformance/tools/test_suite.py` passes; 166 checks failed
  before. The suite has exec cases for the 29 commands that had none (the
  administration commands, which never change the system, and `next`), a
  journal case for every row of the coverage table (rows that no case can
  establish are listed with their reason in `PENDING_ROWS`), correction seeds of
  the new commands, and the placeholder of the identifier of a job in the exec
  and journal cases follows the record `job` (`report/job/fields/id/v`).
- Catalog: `package.install`, `package.remove`, `package.upgrade`, `start`,
  `enable` and `disable` were classified as `irreversible`, although `undo` has
  restored them by the inverse operation since 0.1.1. They are now
  `reversible_if_preserved` with a note that states the condition (a version
  that the repository no longer offers, and a service state that no command
  restores, stay irreversible); `restart` stays `irreversible`. The
  classification is what `nurt check`, the signature in `help` and the
  command pages report; the irreversible stages that a construct announces
  before it runs are unchanged because they follow the effect `external`. The groups
  `package` and `administration` of the documentation, the table of
  the journal coverage, the specification of the catalog and the golden bound
  trees (`catalog_rev`) follow.
- `nurt serve --socket <path>`: the documentation presented the option as
  working or as available in some builds. No build contains a socket
  transport; the option is recognised and ends with exit code 3. The integrator
  guide, the pages of the site and the module comment now say that it is
  reserved and that a host connects with `nurt serve --stdio`.
- Documentation: the `initialize` example of the versions guide shows the
  values the server returns (`ast` 1.1, `language` and `catalog_rev` null,
  `max_inflight` 16); the readme states the state of release 0.1.2; the
  installation page separates the systems on which the code is built from the
  release archives (Linux glibc and musl and Windows MSVC, each on x86_64 and
  aarch64; no macOS archive) and marks the NuGet and Maven channels as planned;
  the ban reasons of `deny.toml` name `saphyr` instead of `yaml-edit`; the
  readmes of the integrations name the workflow files of `.github/workflows`;
  35 examples of the command pages, the cookbook and the git group use absolute
  paths, because the language rejects a relative path (`E_PATH_RELATIVE`).
- Windows: the record of `host` took the version of the system from a file of
  Linux and reported `unknown`. The command now reads the version from the
  system, as it does on macOS.
- Windows: `undo` of a change of packages that must install an earlier version
  was always reported as irreversible, because only `apt` and `dnf` were asked
  whether the repository still offers the version. `winget` (`winget show
  --versions`) and Chocolatey (`choco search --all-versions`) are asked too.
- `package.install` with `version` did not pass the option that lets the
  manager replace an installed version with an earlier one, so `undo` of
  `package.upgrade` failed on `apt` (`apt-get` refuses a downgrade under `-y`
  without `--allow-downgrades`), on Chocolatey (`--allow-downgrade`) and on
  `zypper` (`--oldpackage`). The option is passed whenever `version` is given.
- Windows: `winget install --version` refuses a version earlier than the
  installed one ("No newer package versions are available") unless `--force`
  is given, so `undo` of `package.upgrade` through `winget` failed.
  `package.install` with `version` passes `--force` to `winget`. Run on
  Windows 11 with winget 1.29 and a portable package: version 1.8.2 was
  replaced by 1.7.1.
- Windows: the commands of the group `package` took every row of the tracking
  database of `winget` for an installed package. `winget` keeps the row of a
  removed package and one row for every version of an upgraded one, so
  `package.list` showed a removed package as installed, and `package.remove`
  reported the version before as the version after, stayed irreversible and
  kept no inverse operation. A row now counts only when the system confirms
  it: the package has a directory or a link of `winget`, or an uninstall entry
  of the registry carries the identifier of the package, a product code of
  the row or the name of the program (compared without version, architecture
  and punctuation, because an installer that updates the program outside
  `winget` writes a new product code); of several rows the one whose version
  the uninstall entry shows is taken. A row without a product code counts as
  before. The defect was present in 0.1.1.
- `undo` without a number did not run the inverse operation kept for a change
  of packages, of services or of the system configuration; it ended with
  `E_LOG_NOOP` ("has nothing left to restore"), while `undo` with the
  number of the entry ran it. `undo` without a number now runs the inverse
  operation of the entry that the journal chooses. An entry that an inverse
  operation wrote is undone by its number, and `undo` without a number of an
  elevated entry ends with `E_PRIVILEGE` and the next step, as before.
- `undo` and `redo` with a journal that did not start (for example after a
  failed recovery) applied the restoration, recorded nothing and then failed
  with `E_INTERNAL`. They now refuse before the first change with `E_IO` and
  the problem `journal_unavailable`; `nurt doctor` names the cause.
- An operation that was interrupted (a program started with `run` that was
  killed, a closed window, a crash) is rolled back by the recovery of the
  journal at a later start. When the directory that held a target had been
  removed in the meantime, the rollback failed with `E_NOT_FOUND`, and the
  entry was tried again at every start, without end: the recovery reported
  "journal entries could not be recovered", and the releases 0.1.0 and 0.1.1
  then refused to start. Such an entry now ends as corrupt at the first pass,
  before anything is changed, with the content it preserved kept for
  `nurt journal salvage`; the recovery succeeds and the journal works.
- Windows: a write to a file that a program has mapped into memory, for
  example the file of a running program (system error 1224), was reported as
  `E_IO`. It is reported as `E_IN_USE` and goes through the lookup of the
  programs that use the file, like a sharing violation; the write is not
  retried.
- Windows with a display language other than English: `privilege: auto` did
  not repeat an administration command elevated, because a refusal for missing
  rights was recognised only by its English text. The error category and the
  error identifier of Windows PowerShell, which are the same in every display
  language, and the Polish text of the system error 5 are recognised too.
- Windows with a display language other than English: `accounts.modify`,
  `accounts.remove` and `accounts.password` recorded an empty state of the
  account (full name, home directory, groups, disabled flag), because the
  labels of `net user` were read in English only; `undo` then restored the
  account without them. Such a listing is now read through ADSI. The members
  of a group (`groups.*`) included the closing line of `net localgroup`.
- The error of a failed `package.install`, `package.remove` or
  `package.upgrade` quoted only the standard error of the manager, so on
  Windows it ended with an empty reason: `winget`, Chocolatey and Scoop report
  a failure on standard output. The end of the standard output is quoted when
  the standard error is empty.
- Windows: the registry back end read the class name of a key only when a
  subkey of the key carried a class name, so `undo` restored a key that
  carries a class name and has no such subkey without it. The class name of
  the key is now always read.
- Windows: a write of a registry value, a copy and `undo` created every key of
  the path again, also the keys that exist, and so asked each parent key for
  the right to create subkeys. A change below a key whose parent refuses that
  right to the account failed with `permission_denied`. Only the missing keys
  are created now.
- Windows: a `registry:` path written with the separator of the registry
  (`registry:/HKCU/Software\Example\Name`) was read as one name. A read
  failed with `not_found` or showed paths with wrong names, and a write of a
  value created a value of that name on the root key. Such a path is now
  rejected with `E_INVALID_VALUE` and the advice to write `/` between the
  keys; `\` stays valid in the name of a value below a key. Where the
  correction of the program text applies, it writes `/` and the program runs.
- Windows: a command that reads a drive without a medium (`disks` on a
  computer with an empty card reader or optical drive, a file command on such
  a drive) could stop behind the dialog of the system "There is no disk in the
  drive", which waits for a person. The program now asks the system to return
  the error instead; the programs it starts inherit the setting.
- Windows: `kill` of a process that ended at that moment answered
  `E_PERMISSION`, because the system reports the request for an ended
  process as a refused access; it now answers `E_NOT_FOUND`. The error of a
  program that cannot be started is read before the resources of the start are
  released, so its text is the one of the failed start.
- Windows: the time zone of the host was `UTC` unless the variable `TZ` was
  set, so a commit made by the program carried the offset `+0000` and a new
  schedule counted its hours in UTC. Without `TZ` the program now takes the
  zone of the system under its name of the IANA database.
- Windows: `nurt.exe` reserves 8 MiB for the stack of its main thread, the size
  of the stack on Linux. The linker reserved 1 MiB, and the program parses,
  binds and runs a program on the main thread, so a nesting that Linux accepts
  could end the process on Windows.
- Windows: when `nurt` started without arguments (the shortcut of the Start
  menu or of the desktop, a double click) cannot open the session, the window
  of the console closed together with the message of the error. The program
  now writes the message and waits for Enter when it is the only process of
  its console; a start from the prompt of a shell is unchanged. The same holds
  for a panic of the main thread: its message stays in the window until Enter
  is pressed.
- Documentation: the installation page states the earliest version of Windows:
  Windows 10 for `nurt.exe` and Windows 10 version 1809 (build 17763) for the
  setup program.
- The recovery of a journal of one million entries was measured again on the
  code of this release: 1.3 s in each of three runs of a release build on
  Linux x86_64, against the 5 s that the design assumes. The measurement of
  6.2 s reported for the releases 0.1.0 and 0.1.1 preceded later corrections.

### Known issues

- No macOS archive is published for this release. The code for macOS passes
  `cargo check` and the tests of the continuous integration on the macOS runner.
- The corrections of this release for Windows were built and run on one
  system, Windows 11 (build 26300, English display language): the start of
  `nurt.exe` in a console window and in Windows Terminal, the setup wizard, and
  the tests of the changed packages and of the wizard, a setup for all users
  with its undo, and the installation, upgrade, removal and undo of one
  portable package through `winget`. Not run: the removal of a directory with
  cloud placeholders (OneDrive), the administration commands on a system in
  another display language, the undo of a package change through Chocolatey,
  and through `winget` for a package that has an installer of its own.
- The unit tests of the setup wizard write the entry in "Installed apps",
  `App Paths` and `Path` of the account that runs them. On a machine with an
  installation of Danaco Nurt the installation loses its entry, and
  `uninstall.exe --undo` reports that Danaco Nurt is not installed until the
  setup is run again.
- On Windows, the registry back end does not report whether a key is volatile
  (the Win32 interface has no call for it), so an undone change restores a
  volatile key as an ordinary one.
- The undo of a package change that must install an earlier version is
  reported as irreversible for the managers other than `apt`, `dnf`, `winget`
  and Chocolatey (`pacman`, `zypper`, Homebrew, Scoop): they are not asked
  whether the repository still offers the version.
- No test covers the installation of an earlier version over a later one by
  `dnf`; `package.install` passes it no option for it. Through `winget` the
  installer of the package decides whether an earlier version replaces a
  later one; `--force` only makes `winget` start it.
- `undo` without a number does not step over an entry that changed only
  packages, services or the system configuration and that is already undone
  or was written by an inverse operation: it ends with `E_LOG_NOOP` for
  that entry. Earlier entries are undone by their numbers.
- The administration commands recognise a refusal for missing rights by the
  text of the system program. On Windows the texts of Windows PowerShell
  (every display language), of the English system and of the Polish system
  are recognised; in another display language a refusal by `net`, `shutdown`
  or `tzutil` is reported as `E_STAGE_FAILED`, and `privilege: auto` does not
  repeat the call elevated.
- On Linux and macOS, the time zone of the host is `UTC` unless the variable
  `TZ` is set; the zone of the system is not read.
- No test covers `nurt.exe` on Windows 10: the continuous integration runs on
  the runner `windows-latest`. The setup program refuses a system earlier than
  Windows 10 version 1809 only after it has started.
- Every start of the program that opens the engine asks the system for each
  volume recorded in `volumes.json` of the state directory. A recorded volume
  that is a network drive which no longer answers delays the start by the
  time limit of the network for each such record.
- Every start of the program that opens the engine calibrates the reclaim cost
  of each recorded volume (up to about 150 ms), and the monotonic time of the
  heartbeat of the space service counts from the start of the process, so two
  programs that run at the same time can find the service stopped and keep
  no previous content for a change.
- The journal entry race described under release 0.1.3 applies to this
  release: a change can be made without a journal entry when two state
  directories share the journal of a volume. Fixed in 0.1.5.

## [0.1.1] - 2026-11-27

### Changed

- The preview of `sql` lists the effects of `load_extension` and of the pragmas
  `temp_store_directory` and `data_store_directory` as irreversible entries.

### Added

- `create` makes named pipes and device nodes on Linux and macOS: `type: fifo
  mode: "0660"` and `type: device kind: char|block major: <int> minor: <int>`
  (a device node needs `privilege: elevated`). On Windows both fail with
  `E_OS_ONLY`. Both are journaled as created files, and `undo` removes them.
  `info` and `list` report the types `fifo` and `device`; a device node has
  the fields `major` and `minor`.
- Administration of the firewall, the network and the clock (group `administration`,
  language brief section 10): `firewall.rules`, `firewall.allow`,
  `firewall.deny` and `firewall.remove` on nftables, firewalld and ufw (Linux),
  pf (macOS) and the Windows Defender Firewall; `network.route_add`,
  `network.route_remove` and `network.dns_set` (systemd-resolved,
  `/etc/resolv.conf`, `networksetup`, the Windows interface DNS);
  `clock.timezone_set`, `clock.ntp` and `clock.set`. Each takes
  `privilege: elevated` and reports one `state` change of the target
  `firewall:<rule>`, `route:<destination>`, `dns:<interface>`, `clock:timezone`
  or `clock:ntp` with the value before and after; `undo` runs the inverse
  derived from those values (`firewall.remove` for `firewall.allow`, the
  previous zone, the previous servers, and so on). `clock.set` is irreversible.
  A change that the system already holds is reported as `unchanged`.
- `windows.cim` calls methods: `invoke: "<method>"` with `where` (the selected
  instances) or without it (a static method of the class) and `arguments`
  (text, int and bool values). A method with a documented opposite
  (`StartService` and `StopService`, `Enable` and `Disable`, `Pause` and
  `Resume`) is undone by the opposite call; any other call is irreversible.
- Administration commands for accounts, groups, mounts, the kernel, power and
  disks: `accounts.create`, `accounts.modify`, `accounts.remove` (`keep_home`),
  `accounts.password` (the value is a secret and goes to standard input),
  `groups.create`, `groups.remove`, `groups.add_member`,
  `groups.remove_member`, `mount` and `unmount` (`persistent` edits
  `/etc/fstab` through the journal), `sysctl.set` (`persistent` writes
  `/etc/sysctl.d/90-nurt.conf`), `modules.load`, `modules.unload`,
  `power.restart`, `power.shutdown` (`at`, `delay`, `message`),
  `power.cancel`, `disks.partition` and `disks.format`. Every command reads
  the state it changes, reports `unchanged` when nothing is to do, records the
  state before and after, and accepts `privilege`. `undo` runs the inverse
  command; a password, an immediate restart or shutdown, a cancelled schedule,
  a partition change and a format are irreversible, and the preview of a disk
  change lists the partitions, file systems, mount points and the size of the
  data that is lost.

- Translation of bash into the constructs of the language (language brief,
  section 11): `if`, `elif`, `else`, `case`, `[ ]`, `[[ ]]` and `test` become
  `when`; `for`, `while` and `until` become `each`, `while` and `repeat until`;
  functions become `define` and their calls calls; `$1`, `$2`, `$@`, `shift`
  and `getopts` of a script become `params`; `A && B && C` with changes becomes
  `steps` (in a single call, `E_ONE_EFFECT` carries the `steps` program as its
  first candidate, also for PowerShell); `test ... || CMD` becomes `when not`.
  The translation of the administration programs `mkfifo`, `mknod`, `useradd`,
  `usermod`, `userdel`, `groupadd`, `groupdel`, `gpasswd`, `passwd`, `mount`,
  `umount`, `sysctl -w`, `modprobe`, `rmmod`, `ufw`, `firewall-cmd`, `nft`,
  `iptables`, `ip route`, `resolvectl dns`, `timedatectl`, `date -s`,
  `shutdown`, `reboot`, `poweroff`, `parted`, `mkfs.*` and `sqlite3` writes the
  native commands (rules `B41` to `B44`). `nurt migrate` translates these
  structures, declares the `params` block first and remembers the functions of
  a script. Only `eval`, subshells, groups, the arithmetic `for`, `select`,
  interactive input and here-documents other than `cat > file` stay without a
  translation (`docs/guides/bash-migration.md`).

### Changed

- `sql` has no refusals. A statement that changes anything opens the database
  for writing and journals the file and its `-wal`, `-shm` and `-journal` files
  first; `write` is optional, and `write: false` keeps the call read-only.
  `BEGIN`, `COMMIT` and `END` merge with the transaction of the call,
  `ROLLBACK` ends it with `E_ROLLED_BACK`, `ATTACH` and `DETACH` are allowed
  with every attached file journaled before the first change, `VACUUM INTO` is
  journaled as a created file, `VACUUM` runs after the other statements,
  `load_extension` is allowed (its effects are reported as unknown and
  irreversible) and the pragmas `temp_store_directory` and
  `data_store_directory` are allowed (reported as effects on the whole Nurt
  process, which `undo` does not reset). The file of `ATTACH` and `VACUUM INTO`
  is resolved like every path argument (`E_PATH_RELATIVE` without `base`),
  `file:` URIs are read to their path, the call turns the defensive mode of
  SQLite off when it writes, a preview lists the files of `ATTACH` and
  `VACUUM INTO`, the other database files appear as changes of the report, and
  the kind of each statement is read from its own text.
- Control constructs (language brief, sections 1 to 6 and 8): `when` with
  `otherwise when` and `otherwise`; the loops `each`, `repeat until` and
  `while` with `break`, `continue`, `parallel`, `atomic: false`, `limit` and
  the configuration keys `loop.max_iterations` and `loop.max_time`; `steps`
  for several changes in one call; functions with `define` and the key
  `function.max_depth`; script parameters with `params`, the command
  `nurt run <file> name: value` with `--help`, and the member `params` of the
  request. Each construct is one journal entry, all or nothing, previewed
  without a change and checked before any effect; the report lists its
  `parts`. A parameter of type `bool` written without a value is `true`.
- Syntax tree version 1.1 (`nurt-ast/1` and `nurt-bound/1`): the statements
  `when`, `each`, `repeat`, `while`, `break`, `continue`, `steps`, `define`
  and `params` and the pipeline head `call`. Documents of version 1.0 are read
  unchanged. The grammar is in `spec/grammar.md`.
- Changes of the API of `nurt-syntax`: `lex::Checkpoint` is no longer `Copy`
  (it keeps the open blocks of the lexer); `MutationTx` gains the methods
  `allow_incremental`, `savepoint`, `release_savepoint` and
  `rollback_to_savepoint`, with defaults that keep the old behaviour; `Request`
  gains the member `params`; `Report` gains `parts` and `parts_total`.
- `MutationTx::allow_incremental`: a transaction of the journal may preserve
  further targets after its first change, so that a construct is one entry.

### Added

- Privilege elevation: the call parameters `privilege` (`account`, `elevated`,
  `auto`) and `as_user`, written on a stage, given in the request or on the
  command line (`--privilege`, `--as-user`); the elevation backends `self`,
  `sudo`, `doas` and `run0` (the backend `broker` is reported as
  `not_installed` until the service `nurt-elevation`); the configuration
  section `[privilege]`; elevated entries in the journal of the account, with
  the same numbering, whose copies the account can access, written by the
  elevated process with the rights of the account on Linux and macOS;
  `undo N` and `redo N` of an elevated entry through the same backend, while
  `undo` and `redo` without a number that would restore one end with
  `E_PRIVILEGE` and the next step `undo N privilege: elevated`; and undo of
  elevated changes and of changes to packages and services by inverse
  operations.

### Changed

- `sudo`, `doas` and `run0` in bash lines are translated into `privilege:
  elevated` or `as_user` instead of being rejected; `sudo -i` and `su` end with
  `E_AMBIGUOUS`.
- `E_PRIVILEGE` means that no elevation backend ran the operation or that the
  system denied the elevation; it carries `backend` and `next_steps`.

### Security

- The Git library `gix` and its sub-crates are updated to the 0.91 generation,
  which no longer depends on `heapless` 0.8 (nine advisories about unsound code,
  RUSTSEC-2026-0574 to RUSTSEC-2026-0582).
- The unused `netstat2` dependency and the AVIF encoder of the `image` crate
  (`ravif`, `rav1e`) are removed, which removes the unmaintained `paste` macro
  crate (RUSTSEC-2024-0436). Reading of AVIF files was never enabled.
- OpenPGP signatures of commits and tags are made and checked by GnuPG instead
  of the `pgp` crate, which removes `rsa` 0.9 (RUSTSEC-2023-0071) and
  `crypto-bigint` 0.5 (RUSTSEC-2026-0387) from the dependency graph. The
  program named by `gpg.openpgp.program` or `gpg.program` (`gpg` by default)
  runs through the program service; `git.signing.key_file` is imported into a
  temporary GnuPG home directory. A missing or failing program refuses the
  signature with `E_GIT_SIGN` (problems `program_unavailable` and
  `program_failed`); verification without the program reports the status
  `unsupported`. SSH signatures are unchanged and still made in the process.
- The text extraction of `pdf-extract` 0.12.1 is a crate of the workspace
  (`nurt-pdf-extract`, MIT license) built on `lopdf` 0.47, which no
  longer needs the unmaintained `ttf-parser` crate (RUSTSEC-2026-0192).
- The `chrono` feature is off for `croner`, `lopdf`, `rmcp` (updated to 3.12)
  and, through it, `schemars`. `chrono` stays in the dependency graph only
  through `macos-unifiedlogs` and `russh-util` (RUSTSEC-2026-0543), for which
  `deny.toml` records the reason.
- The lock files of the fuzz targets are regenerated.

### Added

- The command `next` and the field `continuation` of every shortened response:
  a response that leaves lines, records or the end of long
  lines out carries `continuation` (`id`, `unit`, `shown`, `remaining`,
  `cut_lines`) and its text ends with `more: next`; `next`, `next c3`,
  `next 200`, `next c3 200`, `next all` and `next full` return the next part
  from the output file of `run`, from the kept result of a reading command or
  from the cursor of `logs`, without running the program again. The keys
  `continuation.max_age` (`1h`), `continuation.max_count` (`50`) and
  `continuation.max_size` (`256mib`) bound the kept results; an expired
  continuation ends with the new error `E_CONTINUATION_EXPIRED`. The record
  `exec` no longer has the field `read_hint`; `continuation` replaces it.
  The default sizes of the responses are unchanged. A continuation belongs to
  the session that made it and is allocated under a lock file, so that several
  processes can share one state directory. When one program has several stages
  that cut their output, the first one in program order is continued.

### Fixed

- The bindings for Python, Go, Node, Java and .NET read the answers of the
  engine in the shape it returns: `describe` returns its text from the field
  `text` of the description, `catalog` sends the chosen group or command as
  `what`, `correct` returns the program that ran, and a language error of
  `describe`, `help`, `print` or `schema` ends in a language error of the
  binding, not in an empty text or a protocol error. Each binding has tests
  that run against the engine when `NURT_TEST_EXECUTABLE` names it.
- The request types of the Go, .NET and Java bindings carry `params`,
  `privilege` and `as_user`, and the test of the Python binding expects the
  tree format 1.1 that the engine reports.
- The tests of the journal that undo operations create their directories on
  the disk of the build and no longer end with `E_LOG_NOOP` when
  `TMPDIR` is a tmpfs, where the journal of a volume is inactive.
- The code review of 0.1.0 corrected the defects found in every crate of the
  workspace, the bindings, the packaging and the documentation; the main ones:
  - requests of `nurt serve` resolve relative paths against `options.base`;
  - the journal of a volume shared by several accounts gives each operation
    a number of its own, and history shows the entries of the account only;
  - `check` reports the types of fields, `in`, arithmetic and the arguments of
    functions;
  - a corrected name of a changing command is offered as a candidate
    (`E_AMBIGUOUS`) and is not applied by itself;
  - paths that are not valid Unicode keep their native bytes beside their
    display form in reports and journal records (the records `git_status` and
    `git_conflict` and the hunks of `git.show` included, and `query` reads an
    entry of such a name), and report values stay on one line in the text
    views;
  - `registry:` paths are accepted by the file commands on Windows;
  - `nurt fmt` keeps the comments of the program;
  - `nurt schema tool` prints the tool definition for the platforms of the
    integrators, as documented;
  - `service install` writes the user unit where the service manager reads it.
- Defects found by running the whole test suite on Windows and on real Linux
  volumes:
  - a file of the lower layer of an overlay belongs to the volume of the
    overlay, so that the journal preserves it on the right volume;
  - an entry preserved by copy keeps its permissions and times;
  - `clone` on Windows writes the configuration as Git for Windows does (line
    ends, `core.symlinks` from the system configuration) and stores a local
    URL with forward slashes;
  - credential helpers, `gpg.ssh.allowedSignersFile` and GnuPG of Git for
    Windows (an MSYS program, which gets `/c/…` paths) work on Windows;
  - `push` from a second worktree on Windows finds the common directory of the
    repository;
  - the change report of a command that writes through the journal names the
    kind of every changed entry on Windows as well.
  - a cancelled `sql` change stops also when the cancellation comes between
    two statements of its transaction; before, such a cancellation was lost and
    a statement without end kept running.
  - concurrent refreshes of one symbol index on Windows keep the rule "the
    last rename wins"; before, a refresh could fail to store the index while
    another process replaced the same file.
  - change detection by scan finds a file rewritten with the same size within
    the timestamp granularity of the file system (ZFS, ext4 without multigrain
    timestamps, FAT 2 s, HFS+ 1 s) and restores it on undo: a file modified
    less than 3 s before the start of the first scan gets its content hash
    computed in both scans, as the racy-entry rule of the Git index does. Only
    files up to `run.preimage_copy_max` (64 MiB when unlimited) are hashed for
    this; a larger file is still compared by metadata, so a same-size rewrite
    of it within the timestamp granularity stays undetected.
  - an edit, convert or compress after a read, and an `if_match` with the etag
    of a read, refuse with `E_STALE` a file that another program rewrote with
    the same size within the timestamp granularity of the file system: the
    etag (`etag`) of a file whose content was read carries the SHA-256 of the
    bytes returned, and the journal compares it with the current content. Etags
    made from metadata only (`list`, `find`, `info`, git apply) are checked by
    metadata as before. The etag is opaque, and its form depends on the
    operation that made it (with or without the hash, 72 characters longer).
    Etags without the hash are still accepted.

### Changed

- The full-scale undo test of one million removed, moved, replaced or
  extracted files allows an undo of up to six times the duration of the
  operation (three times before); the undo of one million removed files takes
  5.3 times the removal.

- `run.spool_max` defaults to `1gib` instead of `unlimited`: a program that
  writes without end no longer fills the disk; output beyond the limit is
  counted, hashed and reported with the `spool_limit` note.
- Journal: an operation with many small files (a `replace` over thousands of
  files and its `undo`) is several times faster and its entry is proportional to
  the changed content. In a `preserve` call with at least 64 targets the
  previous content of small files (up to 4096 bytes) is kept in the manifest
  instead of a block and a metadata file per file; a transaction with at least
  64 targets flushes its new files and directories with one call before the
  commit instead of one flush per file; the volume of a directory is described
  once per directory. Manifests of operations with at least 256 targets have
  format version 2 (packed target records, same digest rule); journals written
  by 0.1.0 are read unchanged, and a reader of version 1 rejects version 2.
  The items of an undo or redo entry are packed with the targets, so that the
  entry of an undo of thousands of files is about seven times smaller.
- `run`: the response is short by default. The text of all streams together
  fits in `max_bytes` (new parameter, key `output.max_bytes`, 4096 bytes, `0`
  is no limit), filled with the errors found, the end of standard error, the
  end of standard output and the beginning; a line longer than 400 characters
  is cut and ends with `… [+N characters]`. `dedupe` is on by default and also
  collapses lines that differ only in numbers, versions or the names after
  `Compiling` and similar words. After exit code 0, `show: auto` returns the
  last 5 lines and the field `digest` instead of the first 20 and last 40
  lines. After a failure with more than 20 lines of output, the output of
  `cargo`/`rustc` and `pytest` is recognised: the field `diagnostics` holds
  the numbers of errors and warnings and the first 10 distinct errors with
  file, line, column, code and message, and the text keeps the last 10 lines.
  A cut response carries `read_hint`, a sentence with `read` and `search`
  commands that read the rest from the output file. Pass `dedupe: false`,
  `max_bytes: 0` or `head` and `tail` to get the earlier behaviour.
- Linux: the executable and the library link liblzma statically; the only
  shared libraries are `libc.so.6`, `libm.so.6`, `libgcc_s.so.1` and the
  dynamic loader, so the program runs on a system without `liblzma.so.5`. The
  `.deb` package no longer depends on `liblzma5`.
- `nurt-service` compiles for the target `x86_64-unknown-linux-musl`
  (`sched_param` and `pthread_t` differ from glibc), and the release procedure
  builds the static musl archive `nurt-<version>-x86_64-unknown-linux-musl`.
- The start banner of an interactive session shows the mark of Danaco Nurt in
  half blocks (ASCII on terminals without UTF-8) in its two colours, instead of
  the name in letters.
- The colours of the mark in the terminal follow the production identity:
  silver `#DDE1E6` (palette 254) and gold `#C9A15A` (palette 179).
- The Windows executable and the documentation site use the new icon and
  favicon.

### Known limitations

- No macOS archive is built; the code for macOS passes `cargo check` for
  `x86_64-apple-darwin` and `aarch64-apple-darwin`, but it is not run.
- The journal entry race described under release 0.1.3 applies to this
  release: a change can be made without a journal entry when two state
  directories share the journal of a volume. Fixed in 0.1.5.

## [0.1.0] - 2026-11-22

First release.

### Added

- Cargo workspace with the crates of the engine, the command line program, the
  C interface and the test support libraries.
- Contract crate `nurt-contracts` with the shared interfaces and data formats.
- Command catalog and specification documents.
- Language: lexer, parser with three syntax variants, correction of programs,
  binding against the command catalog, printing, help and descriptions in
  several layers, migration of Bash and PowerShell programs and a language
  server.
- Engine: planning, checking and execution of programs, structured reports of
  effects in text, JSON and Markdown form, pagination, sessions, candidates for
  ambiguous programs and cancellation.
- Undo journal: every change to files, provider values and repository state
  that the program can preserve is recorded and can be reviewed, undone and
  redone; recovery after a crash; retention limits; history queries. Effects
  that cannot be preserved are recorded as irreversible and reported
  separately.
- Command groups: files, text, archives, notebooks, structured documents,
  source code analysis with a language server client, processes, tests and
  analysis, version control implemented in Rust, system, network, scheduling,
  services and programs.
- Command line program with the subcommands `exec`, `check`, `script`, `repl`,
  `serve`, `journal`, `mcp`, `lsp`, `migrate`, `service` and `ext`; the Model
  Context Protocol server; the C interface (`libnurt`, `nurt.h`); bindings for
  several languages; a conformance suite and benchmarks.
- Packaging for Linux, macOS and Windows, release automation and integrations
  for editors and containers.
- License, notice, contribution guide, security policy and code of conduct.
- OpenPGP signature of `checksums.txt` and of the release tag, the Authenticode
  signature of `nurt.exe`, and the public key and certificate in
  `packaging/release`; see `SECURITY.md` for the verification.
- Dependency policy for `cargo-deny`, continuous integration on Linux, macOS
  and Windows, and a repository hygiene check.
- The banner of an interactive session draws the name of the product with
  characters in silver and gold; the prompt is gold with a silver indicator and
  the cursor is a blinking underscore while a line is typed. The highlighting of
  a typed line uses gold for commands, silver for the pipe and cyan for strings.
  A terminal that reports 24-bit colour shows exactly the colours of the mark,
  any other terminal the nearest colours of the 256-colour palette.
- The visual identity in `branding`: the mark of two chevrons turned by 180
  degrees, the application icons, the favicon of the documentation site, the
  lockups with the name drawn in letters of its own, a render of the mark and the identity guidelines.
- `nurt.exe` carries version information and a manifest with the execution
  level `asInvoker`, long path support and the UTF-8 code page, and the icon
  of the product.
- `install.ps1` installs for the current user by default and for all users into
  `%ProgramFiles%\Nurt` with `NURT_SCOPE=machine` from a terminal that runs as
  administrator; it installs the documentation next to the executable.
- The archives hold the documentation site, the completion scripts for five
  shells and, on Linux, the manual pages; `packaging/release/pack.py` assembles
  them reproducibly.
- The shared library `libnurt.so.1` records the SONAME `libnurt.so.1`.
- Every commit of the `main` branch is signed with a dedicated OpenPGP key; see
  `SECURITY.md`.

### Known limitations

- The journal is active on volumes that keep a journal; changes on volumes held
  in memory, such as `tmpfs`, are reported as irreversible.
- This release has archives for Linux (glibc, x86-64) and Windows (MSVC,
  x86-64). The Windows archive and `install.ps1` were run on Windows 11 only,
  and the registry provider is available only on Windows. The code for macOS
  exists, but no macOS archive is built. `install.sh` takes the glibc archive of
  Linux because the release has no musl archive.
- Native extensions are not available; extensions are WebAssembly modules.
- The subcommand `journal` offers only `salvage`; the other journal operations
  are commands of the language.
- The recovery time of 5 seconds for a journal of one million entries is not
  confirmed: the last measurement was 6.2 seconds, before later corrections.
- The certificate that signs `nurt.exe` is issued by Danaco Holding Group
  Sp. z o.o. itself, not by a public certification authority. Windows reports
  the publisher as unverified until a certificate of a public authority replaces
  it.

[Unreleased]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.18...HEAD
[0.1.18]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.17...v0.1.18
[0.1.17]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.16...v0.1.17
[0.1.16]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.15...v0.1.16
[0.1.15]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.14...v0.1.15
[0.1.14]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.13...v0.1.14
[0.1.13]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.12...v0.1.13
[0.1.12]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.11...v0.1.12
[0.1.11]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.9...v0.1.11
[0.1.9]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.7...v0.1.9
[0.1.8]: https://github.com/DanacoOfficial/danaco-nurt/releases/tag/v0.1.9
[0.1.7]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.3...v0.1.5
[0.1.3]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/DanacoOfficial/danaco-nurt/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/DanacoOfficial/danaco-nurt/releases/tag/v0.1.0

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
