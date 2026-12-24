---
title: Nurt for bash users
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/cheatsheets/nurt-for-bash-users.md -->
<!-- Responsibility:   Documents Nurt for bash users. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-06 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Nurt for bash users

Every row pairs a Bash command with its form in Nurt. The last column states whether Nurt corrects the habit automatically, rejects it with an error that carries the fix, or rejects it with an error that carries no program and asks for the program of the row.

The paths are those of a Linux host, and the call parameter `base` is `/home/user/app`.

## Files and directories

| Rule | Bash | Nurt | Result |
|---|---|---|---|
| B01 | `rm -rf /home/user/app/build` | `remove "/home/user/app/build"` | corrected automatically: recursion is implicit and a missing path is skipped |
| B01b | `rm -- /home/user/app/a.txt` | `remove "/home/user/app/a.txt" recursive: false on_missing: error` | corrected automatically: `--` ends the options in `rm`, `cp`, `mv`, `mkdir`, `touch` and `cat`; the words after it are paths |
| B02 | `rm /home/user/app/build/*.tmp` | `find "/home/user/app/build" glob: "*.tmp" depth: 1 hidden: false type: any \|> filter type != "directory" \|> remove recursive: false on_missing: error` | corrected automatically: the glob is expanded as bash would, without recursion |
| B03 | `mv /home/user/a.txt /home/user/archive` | `move "/home/user/a.txt" to: "/home/user/archive"` | corrected automatically |
| B04 | `cp -r /home/user/app /home/user/backup` | `copy "/home/user/app" to: "/home/user/backup" preserve: false` | corrected automatically |
| B05 | `mkdir -p /home/user/app/out` | `create "/home/user/app/out" type: directory` | corrected automatically |
| B06 | `touch /home/user/app/a.txt` | `create "/home/user/app/a.txt" type: file on_exists: touch` | corrected automatically |
| B07 | `chmod -R 755 /home/user/app/bin` | `attributes "/home/user/app/bin" mode: "755" recursive: true` | corrected automatically |
| B09 | `ln -s /home/user/app/src /home/user/link` | `create "/home/user/link" type: link target: "/home/user/app/src"` | corrected automatically |
| B13 | `ls -la /home/user/app` | `list "/home/user/app" \|> select [mode, owner, group, size, modified, name]` | corrected automatically |
| B14 | `find /home/user/app -name '*.go' -type f` | `find "/home/user/app" glob: "**/*.go" type: file` | corrected automatically |
| B37 | `stat /home/user/app/a.txt` | `info "/home/user/app/a.txt"` | corrected automatically |
| B01c | `rm -f /home/user/app/{a,b}.tmp` | `remove "/home/user/app/a.tmp" "/home/user/app/b.tmp" recursive: false` | corrected automatically: braces are expanded as in the shell; `for i in {1..10}` is `each 1..10 as i { … }` |

## Reading and searching text

| Rule | Bash | Nurt | Result |
|---|---|---|---|
| B10 | `cat /home/user/app/a.txt` | `read "/home/user/app/a.txt"` | corrected automatically |
| B11 | `tail -n 20 /home/user/app/a.log` | `read "/home/user/app/a.log" last: 20` | corrected automatically |
| B12 | `wc -l /home/user/app/a.txt` | `lines "/home/user/app/a.txt" \|> count` | corrected automatically |
| B15 | `grep -rni 'todo' /home/user/app/src` | `search /todo/ "/home/user/app/src" case_sensitive: false` | corrected automatically: a pattern in basic regular expression syntax is converted with an assumption that the report names |
| B16 | `sed -i 's/oldName/newName/g' /home/user/app/a.go` | `replace /oldName/ "newName" in: ["/home/user/app/a.go"]` | corrected automatically |
| B17 | `sed -n '10,20p' /home/user/app/a.go` | `read "/home/user/app/a.go" lines: 10..20` | corrected automatically |
| B37b | `sha256sum /home/user/app/a.tar.gz` | `hash "/home/user/app/a.tar.gz"` | corrected automatically |
| B37c | `diff /home/user/a.txt /home/user/b.txt` | `diff "/home/user/a.txt" "/home/user/b.txt"` | corrected automatically |
| B37d | `du -h /home/user/app` | `list "/home/user/app" depth: 1 type: directory view: sizes` | corrected automatically |

## Writing text

| Rule | Bash | Nurt | Result |
|---|---|---|---|
| B19 | `echo "dist/" >> /home/user/app/.gitignore` | `write "/home/user/app/.gitignore" "dist/\n" mode: append` | corrected automatically |

## Archives

| Rule | Bash | Nurt | Result |
|---|---|---|---|
| B34 | `tar -xzf /home/user/dl/data.tar.gz -C /home/user/data` | `archive.extract "/home/user/dl/data.tar.gz" into: "/home/user/data"` | corrected automatically |
| B34b | `gzip /home/user/app/a.log` | `compress "/home/user/app/a.log" keep: false` | corrected automatically |

## Processes and system

| Rule | Bash | Nurt | Result |
|---|---|---|---|
| B35a | `ps aux` | `processes` | corrected automatically |
| B35b | `df -h` | `disks` | corrected automatically |
| B35f | `df -h /home/user` | `disks "/home/user"` | corrected automatically |
| B35c | `ss -ltnp` | `ports protocol: tcp` | corrected automatically |
| B35d | `printenv` | `environment` | corrected automatically |
| B35e | `which git` | `program.find "git"` | corrected automatically |
| B36 | `kill -9 4132` | `processes pid: 4132 \|> stop signal: kill` | corrected automatically |
| B36b | `kill -USR1 4132` | `processes pid: 4132 \|> signal usr1` | corrected automatically: the program goes on after the signal; stop would end it after grace |
| B36c | `kill -l` | `signals` | corrected automatically |
| B36d | `killall -HUP nginx` | `processes name: "nginx" \|> stop signal: hangup` | corrected automatically |
| B36e | `renice -n 10 -p 4132` | `processes pid: 4132 \|> renice 10` | corrected automatically |
| B36f | `ulimit -n 4096` | `session max_open_files: 4096` | corrected automatically: the limit applies to every program of the session |
| B36g | `umask 022` | `session umask: "022"` | corrected automatically |
| B36h | `wait` | `jobs wait: 1h until: all_finished` | corrected automatically: the wait ends after the time given, at most run.max_wait |
| B36i | `disown` | `jobs state: running \|> disown` | corrected automatically |

## Running programs

| Rule | Bash | Nurt | Result |
|---|---|---|---|
| B29 | `npm run build &` | `run ["npm", "run", "build"] background: true` | corrected automatically: `&` becomes background: true; the program runs in the directory of the call |
| B30 | `timeout 60 make test` | `run ["make", "test"] timeout: 1m` | corrected automatically: the limit becomes timeout:; the program runs in the directory of the call |
| B30b | `nohup make test` | `run ["make", "test"] background: true` | corrected automatically: nohup becomes background: true, a job of a supervisor process that survives the console; the program runs in the directory of the call |
| B20 | `cd /home/user/app && make` | `run ["make"] cwd: "/home/user/app"` | corrected automatically: only a change to an absolute directory in the same line is converted |
| B31 | `CI=1 npm test` | `run ["npm", "test"] env: {"CI": "1"}` | corrected automatically: the assignment becomes env:; the program runs in the directory of the call |
| B60 | `make test -j4` | `run ["make", "test", "-j4"]` | corrected automatically: a program of the system needs neither run nor a list; the words keep the quoting of the shell |
| B60b | `^find /home/user/app -name build` | `run ["find", "/home/user/app", "-name", "build"]` | corrected automatically: a program of the system runs as written, in the same call; the prefix ^ runs the program although Nurt has a command of that name |
| B61 | `grep --null-data error /home/user/app/a.log` | `run ["grep", "--null-data", "error", "/home/user/app/a.log"]` | corrected automatically: a flag that has no equivalent in Nurt does not stop the call: the program runs as written, without a shell, and the report says fallback: run |
| B20b | `export FOO=bar` | `session env: {"FOO": "bar"}` | corrected automatically: alone in the line the variable stays for the programs of the session; before a program in the same line it becomes the parameter env of run |

## Network

| Rule | Bash | Nurt | Result |
|---|---|---|---|
| B32 | `curl -s https://example.com/health` | `http.request "https://example.com/health" follow_redirects: false` | corrected automatically |
| B32c | `curl -s https://example.com/a \| grep foo` | `http.request "https://example.com/a" follow_redirects: false find: /foo/ find_context: 0` | corrected automatically: `find` keeps the paragraphs of the page that match, not single lines |
| B32b | `wget -O /home/user/a.tar.gz https://example.com/a.tar.gz` | `http.download "https://example.com/a.tar.gz" "/home/user/a.tar.gz"` | corrected automatically |

## Git

| Rule | Bash | Nurt | Result |
|---|---|---|---|
| B38 | `git -C /home/user/app status` | `git.status "/home/user/app"` | corrected automatically |

## Services and packages

| Rule | Bash | Nurt | Result |
|---|---|---|---|
| B40 | `systemctl restart nginx` | `services name: "nginx" \|> restart` | corrected automatically |
| B40b | `apt install -y ripgrep` | `package.install ["ripgrep"] manager: apt` | corrected automatically |

## Control flow

| Rule | Bash | Nurt | Result |
|---|---|---|---|
| B41 | `while read line; do gzip "$line"; done < /home/user/app/files.txt` | `each (lines "/home/user/app/files.txt") as line {     compress @line.text keep: false }` | corrected automatically: the loop is `each (lines "/home/user/app/files.txt") as line { compress @line.text keep: false }`: a `read` loop with `done < file` or `cat file \|` before it is an `each` over the lines, and the line is the field text |
| B41b | `tail -f /home/user/app/a.log` | `run ["tail", "-f", "/home/user/app/a.log"] background: true` | error without fix: Nurt has no command that follows a file; run the program as a job and read it with `jobs` |
| B26b | `echo "version: $(cat /home/user/app/VERSION)"` | `let version = read "/home/user/app/VERSION"` | error without fix: the result of a program is not substituted inside text; bind it with `let` and pass `@version` |
| B22 | `mkdir /home/user/out && cp /home/user/a.txt /home/user/out` | `create "/home/user/out" type: directory parents: false` | error with fix: two changing commands are not run in one program; the fix is one call per change, this is the first |
| B25 | `rm -rf "$BUILD"/*` | `find "/home/user/app/build" glob: "*" depth: 1 \|> remove` | error without fix: the variable BUILD is not defined; assign it before (`BUILD=/home/user/app/build`) or write the directory |
| B28 | `sudo systemctl restart nginx` | `services name: "nginx" \|> restart privilege: elevated` | corrected automatically: the program runs with the call parameter privilege: elevated; sudo -u NAME gives as_user |
| B50a | `for ((i=1; i<=9; i+=2)); do mkdir -p /home/user/out; done` | `each 1..9 as i step: 2 {     create "/home/user/out" type: directory }` | corrected automatically |
| B50b | `while read line; do mkdir -p /home/user/out; done < /home/user/list.txt` | `each (lines "/home/user/list.txt") as line {     create "/home/user/out" type: directory }` | corrected automatically |
| B50c | `read -p "Name: " name` | `let name = ask "Name: "` | corrected automatically: the answer is the record of the question; $name becomes @name.value |
| B50d | `select c in red green; do mkdir -p /home/user/out; break; done` | `repeat until: false {     let c = ask "#? " choices: ["red", "green"]     create "/home/user/out" type: directory     break }` | corrected automatically |
| B26 | `DIR=/home/user/app` | `let dir = evaluate "/home/user/app"` | corrected automatically: `NAME=value` on a line of its own is the statement `let` with the name in lower case; `$DIR` is then `@dir`, and in a text `"{@dir}/src"` |
| B25b | `TAG="build-$$"` | `let tag = evaluate format("build-{}", pid())` | corrected automatically: `$$`, `$PPID`, `$HOSTNAME` and `$RANDOM` are `pid()`, `parent_pid()`, `hostname()` and `random(0..32767)`, and `$#` in a script is `len(@args)`; `i=$((i + 1))` and `${v#p}`, `${v%p}`, `${v/a/b}`, `${#v}`, `${v^^}`, `${v:-x}` become functions when the variable was assigned before |
| B31b | `export CI=1` | `session env: {"CI": "1"}` | corrected automatically: without a program after it `export` sets the variable for the later runs of the session, and `unset NAME` gives `null`; before a program the variable stays in the run (`env:`) |

## Programs of the system

| Rule | Bash | Nurt | Result |
|---|---|---|---|
| B62 | `jq -r .name /home/user/app/a.json` | `run ["jq", "-r", ".name", "/home/user/app/a.json"]` | corrected automatically: a program that Nurt has no command for runs as written, without a shell; every flag is passed to the program |
| B62b | `docker ps -a` | `run ["docker", "ps", "-a"]` | corrected automatically |
| B24 | `make test \| tail -20` | `run ["make", "test"] tail: 20` | corrected automatically: head, tail and grep after a program are the parameters head, tail and filter of run |
| B17b | `cat /home/user/app/a.log \| sed -n '2,4p'` | `lines "/home/user/app/a.log" \|> filter no >= 2 and no <= 4` | corrected automatically: sed after a command that gives lines is a stage; s/a/b/g is replace, d and p with addresses are filters |
| B16b | `cat /home/user/app/a.log \| sed 's/foo/bar/g'` | `lines "/home/user/app/a.log" \|> replace /foo/ "bar"` | corrected automatically: without g sed replaces the first match of every line, so the pattern is anchored to the first match of a line |
| B14b | `find /home/user/app -type f -empty` | `find "/home/user/app" type: file \|> filter size == 0b` | corrected automatically: -empty is translated for files only |
| B63e | `cat /home/user/app/a.txt \| tr -d '\r'` | `lines "/home/user/app/a.txt" \|> replace /[\r]/ ""` | corrected automatically: tr after a command that gives lines is a stage: -d, -s and single characters are replace |
| B63f | `cat /home/user/app/a.txt \| tr a-z A-Z` | `lines "/home/user/app/a.txt" \|> select text: upper_ascii(text)` | corrected automatically: tr a-z A-Z and tr [:lower:] [:upper:] are upper_ascii(text), and the reverse is lower_ascii(text); like tr they change only the letters a-z, while upper and lower change every letter |
| B63 | `ping -c 3 example.org` | `network.ping "example.org" count: 3` | corrected automatically: a program with a command of Nurt is replaced by it |
| B63b | `journalctl -u nginx -n 50` | `logs unit: "nginx" limit: 50` | corrected automatically |
| B63c | `xz -d /home/user/app/a.log.xz` | `decompress "/home/user/app/a.log.xz" keep: false` | corrected automatically: xz removes the source file unless -k is given |
| B63d | `cut -d, -f1,3 /home/user/app/a.csv` | `lines "/home/user/app/a.csv" \|> select text: choose(contains(text, ","), choose(len(split(text, ",")) >= 3, join([at(split(text, ","), 0), at(split(text, ","), 2)], ","), choose(len(split(text, ",")) >= 1, at(split(text, ","), 0), "")), text)` | corrected automatically: cut with a delimiter of one character and a list of columns is split and select; characters, bytes and open ranges run as the program |
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
