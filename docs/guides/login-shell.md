---
name: login-shell
description: Nurt as the login shell of an account and as the interpreter that other programs call with -c, from a script with #! or with the program on the standard input.
commands: [run, write, accounts.modify]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/login-shell.md -->
<!-- Responsibility:   Guide: nurt as the login shell of an account and as the interpreter that other programs call with -c, from a script with #!. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# login-shell

## How a program calls a shell

Other programs call the shell of an account in four ways. `nurt` answers all of them.

| Call | Meaning |
|---|---|
| `nurt -c "<program>" [name: value ...]` | Run one program and end, as `bash -c` and `pwsh -Command`. The arguments after the program are the values of its `params`. |
| `nurt -l`, `nurt --login`, a name that starts with `-` | A login shell: on a terminal the profile files are read before the startup files. `login`, `su -` and `sshd` start the shell of an account under the name `-nurt`. |
| `nurt -i` | An interactive session. |
| `nurt -`, `nurt` with a pipe | Read the program from the standard input and run it as a script. |

The options can be written in a group, `nurt -lc "<program>"`. A first argument that is an existing file with the extension `.nurt` runs the file with the remaining arguments as its parameters, so a file that starts with `#!/usr/bin/env nurt` and is executable runs with `./clean.nurt dir: /srv/app`. The executable called as `sh`, `bash`, `dash` or `ash` (a link with that name) stands in for the shell of the system and reads a line as shell text.

## What `-c` runs

`nurt -c` takes a line that another program wrote for a shell: `sshd` for a command given to `ssh`, `scp`, `rsync` and `git` over `ssh`, `make` with `SHELL=nurt`, `npm` with `script-shell`, the hooks of `git`. The line is run in this order, and no step starts `/bin/sh`:

1. A *protocol command* (`git-upload-pack`, `git-receive-pack`, `git-upload-archive`, `scp -t`, `scp -f`, `rsync --server`, `sftp-server`) starts its program with the standard streams of the shell, byte for byte. `scp`, `rsync` and `git clone` over `ssh` work with an account whose shell is `nurt`.
2. The engine checks the line. A program of the language, and text in bash notation that the correction translates into a program (`cd /srv/app && make test`, `rm -rf build`, `ls -la`), is run, and its report is the output.
3. A *simple command* that the engine does not know, words with `'…'`, `"…"` or backslash quoting and nothing else of the shell, starts its program without a shell, with the standard streams of the shell: `git-lfs-authenticate '/srv/a.git' download`.
4. Any other shell text (lists, pipes, redirections, variables, loops) that has no translation ends with the error `E_SHCOMPAT_PENDING` and names the line, until the compatibility interpreter of `nurt` is connected to the executable. `nurt migrate script.sh` translates a script file and names the lines it cannot translate.

The relative paths of a line are resolved against the directory of the process: `-c` sets the call parameter `base` to it.

## Make `nurt` the shell of an account

On Linux and macOS the shell of an account must be listed in `/etc/shells`. The packages `.deb` and `.rpm` add `/usr/bin/nurt` there when they are installed and remove it when they are removed. For another location, run these programs once with the rights of the administrator; each is a program of the language:

```text
write "/etc/shells" text: "/usr/local/bin/nurt\n" mode: append privilege: elevated
accounts.modify "ann" shell: "/usr/local/bin/nurt" privilege: elevated
```

The second line is `chsh -s /usr/local/bin/nurt ann` or `usermod -s`. To check the account before the first login, open a second session with the old shell and test `ssh ann@host`, `scp`, `rsync` and `git clone` with the new shell in the first one.

## Return to bash

The administrator returns an account to bash with the same command, and an account that cannot log in is repaired from the console of the machine or from another account:

```text
accounts.modify "ann" shell: "/bin/bash" privilege: elevated
```

Without `nurt` at all, `chsh -s /bin/bash ann` or `usermod -s /bin/bash ann` does the same. Removing the package `nurt` removes `/usr/bin/nurt` from `/etc/shells`; change the shell of the accounts first.

## Replace bash and dash with `nurt`

The executable runs the POSIX sh and bash interpreter of the crate `nurt-shcompat` when it is called as `sh`, `dash`, `ash` (dialect `sh`) or `bash` (dialect `bash`), or with the subcommand `nurt sh` and `nurt bash`. It takes the options of the shell (`-c`, `-s`, `-i`, `-l`, `-e`, `-u`, `-x`, `-o name`, `--norc`, `--noprofile`, `--rcfile file`, `--version`) and returns the exit status of the script. The report of a run that goes through the engine carries the note `compat: sh` or `compat: bash`.

```text
nurt bash -c 'a=(x y z); echo "${#a[@]} ${a[1]}"'
nurt sh -c 'for f in /etc/*.conf; do echo "$f"; done | head -n 2'
nurt bash --version
```

The first line prints `3 y`, the second the first two `.conf` files of `/etc`, and the third the version line of the emulated bash.

## Packages that replace bash and dash

The archives and `install.sh` create the links `sh`, `bash` and the other names next to `nurt` in the directory of the program. To let the system itself use `nurt` as `/bin/sh` and `/bin/bash`, install the package `nurt-shell` (built by `packaging/deb/build-shell-deb.sh`, and a subpackage of the `.rpm`). It links `/usr/bin/sh`, `/usr/bin/bash`, `/usr/bin/rbash` and `/usr/bin/dash` to `nurt`, lists the shells in `/etc/shells`, and replaces the packages `bash` and `dash`:

```text
apt-get install ./nurt_0.1.6_amd64.deb ./nurt-shell_0.1.6_amd64.deb
```

After this `apt` removes `bash` and `dash`, and the maintainer scripts of the other packages, `systemd` units, `cron`, `make` and the hooks of `git` run on the interpreter built into `nurt`. The script `tools/shcompat/debian-acceptance.sh` checks this on a Debian 13 machine that can be rebuilt. The way back is `apt-get install bash dash`, which removes `nurt-shell`. Removing the package `nurt-shell` removes its lines from `/etc/shells`; change the shell of the accounts first.

## Windows

The installer writes the profile "Danaco Nurt" for Windows Terminal (the option "Windows Terminal profile"). To open every new tab with `nurt`, choose the profile as the default in Windows Terminal: Settings, Startup, Default profile, "Danaco Nurt". The profile starts `nurt.exe` on a terminal, which reads the startup file `%APPDATA%\nurt\init.nurt`; the system file is `%PROGRAMDATA%\nurt\init.nurt`. For the console host without Windows Terminal, start `nurt.exe` as the program of a shortcut. The options `-c`, `-l` and `-` and the call as a script (`nurt script.nurt`) work as on Linux; `#!` lines are read by `nurt` and ignored by the system.

## macOS

The same as Linux: list `nurt` in `/etc/shells` and set it as the shell of an account with `accounts.modify`. `chsh -s /bin/zsh` returns the account to the shell of the system.

## Startup files

An interactive session reads, before the first prompt, the system file and the file of the account, in this order; a login shell reads `profile.nurt` of both places before them.

| System | System files | Files of the account |
|---|---|---|
| Linux, macOS | `/etc/nurt/profile.nurt`, `/etc/nurt/init.nurt` | `$XDG_CONFIG_HOME/nurt/profile.nurt`, `$XDG_CONFIG_HOME/nurt/init.nurt` (`~/.config/nurt` without the variable) |
| Windows | `%PROGRAMDATA%\nurt\profile.nurt`, `%PROGRAMDATA%\nurt\init.nurt` | `%APPDATA%\nurt\profile.nurt`, `%APPDATA%\nurt\init.nurt` |

The variable `NURT_INIT_FILE` names one file that replaces the startup files. On Linux and macOS a file is read only when it and its directory belong to the account or to the administrator and the group and others cannot write them; otherwise the shell names the file on the error output and skips it. A script, `-c` and a pipe read no startup file. The content of the files is described in the guide `interactive-shell`.

## Scenarios of the acceptance check

The scenarios are run on a clean Debian 13 machine with a test account whose shell is `nurt`, and on Windows 11 with the profile of Windows Terminal. They are in `packaging/tests/login-shell-scenarios.sh`:

| Scenario | Expected |
|---|---|
| `su - test` and a login on the console | The banner and the prompt of `nurt`; `version` prints the version line. |
| `ssh test@host 'list "/etc" depth: 1'` | The report of the program on the standard output of `ssh`. |
| `ssh test@host 'cd /etc && ls'` | The same report from the translation of the line. |
| `scp file test@host:/tmp/` and `scp test@host:/etc/hostname .` | The file is copied in both directions. |
| `rsync -a dir/ test@host:/tmp/dir/` | The directory is synchronised. |
| `git clone test@host:/srv/repo.git` | The repository is cloned over `ssh`. |
| `vim`, `less` in the session | A program that needs a terminal works; this needs the terminal of `run`, which is a separate change of the same release. |
| `bash -c 'exit 0'` with the shell back to `/bin/bash` | The account is back on bash. |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
