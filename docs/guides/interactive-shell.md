---
name: interactive-shell
description: The interactive session as the daily shell: the startup file, aliases, functions, the prompt, edit modes and key bindings, history references, fc, and the completion of the arguments of other programs.
commands: [run, write, read]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/interactive-shell.md -->
<!-- Responsibility:   Guide: the interactive session as the daily shell: the startup file, aliases, functions, the prompt, edit modes and key bindings, history references, fc, and the completion of the arguments of other programs. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# interactive-shell

## The startup file

Before the first prompt an interactive session reads `init.nurt` of the system and then of the account; the places and the rules of trust are in the guide `login-shell`. The file holds statements of the language and the words of the shell, one statement after another. A statement may span several lines when its brackets and texts are open or a line ends with `|>`; a line that starts with `|>` continues the line before. A statement that ends with an error is named with its line, and the file goes on.

```text
# ~/.config/nurt/init.nurt
alias ll = "list view: table"
alias gs = "git.status"
prompt "{dir}{git: (|)} {code:[|]}{sigil} "
edit_mode vi
bind "ctrl-l" clear-screen

define greet(name: text) {
    write "/tmp/greeting.txt" text: "hello"
}
```

A function defined in the startup file, or typed in the session, is available in every later line: a line that calls it runs together with the definitions. A file in bash notation or of PowerShell is read with `source`: `source ~/.bashrc` translates the statements that configure a shell (aliases, `PS1`, `bind`, `set -o vi`, `complete`) into the words below and names how many statements it could not translate.

## The words of the shell

| Word | Meaning |
|---|---|
| `alias NAME = "text"` | Make `NAME` stand for `text` in the first word of a stage. `alias` lists, `alias NAME` shows one, `alias NAME='text'` is read as well. |
| `unalias NAME ...`, `unalias -a` | Remove aliases. |
| `prompt "format"`, `prompt right "format"` | Set the left or the right prompt; `prompt right off` removes the right one; `prompt` shows the settings. |
| `prompt function`, `prompt default` | Take the prompt from the function `prompt`, or return to `session.prompt` or the prompt of the product. |
| `edit_mode emacs`, `edit_mode vi` | Choose the edit mode; without an argument it writes the mode. |
| `bind "key" action`, `bind normal "key" action` | Bind a key; `normal` is the normal state of the vi mode; `bind` lists the bindings and the actions. |

## Files, variables, directory and history

| Word | Meaning |
|---|---|
| `source "file"` | Run the statements of a file; a file that is not `.nurt` is translated. |
| `export NAME=value ...`, `export`, `unset NAME ...` | Set, list and remove the variables that the programs started by the shell without the engine receive. In a call of `nurt -c` with a session name they are kept for the next call. |
| `cd [directory]`, `cd -`, `pwd` | Make a directory the base directory of the session; `~` is the home directory and `cd -` returns to the directory before the last `cd`. Without a directory `cd` writes the base directory, as `pwd` does. A call of `nurt -c` with a session name keeps it for the next call. |
| `shell_history [count]` | List the lines of the session with their numbers. |
| `fc [-e editor] [-lnr] [first [last]]`, `fc -s [old=new] [line]` | List lines, edit them in an editor and run the result, or run a line again. |
| `complete ...` | Declare, import, list or remove the completion of the arguments of other programs. |

An alias is expanded in the first word of every stage of a line, once in a chain, so `alias list = "list view: table"` is safe. A function is `define name(parameter: type = default) { … }`; the function `prompt` may give the prompt.

## The prompt

The prompt of the product shows the base directory, the branch of its git repository, and after a line that failed the exit code in brackets: `Nurt /srv/app (main) [1]>`. `session.prompt` of the configuration and `prompt "format"` set the format of the left prompt. A format is text with placeholders in braces; `{{` and `}}` write the braces.

| Placeholder | Value |
|---|---|
| `{dir}`, `{dirname}` | The base directory with the home directory as `~`, and its last segment. |
| `{git}`, `{git: (\|)}` | The branch of the repository that holds the base directory, or the text around `\|` written around the branch; nothing outside a repository. |
| `{code}`, `{code:[\|]}` | The exit code of the last program; the second form writes it only when it is not 0. |
| `{time}`, `{time:+02:00}` | The time of day `HH:MM:SS` in UTC, or with a fixed offset. |
| `{user}`, `{host}`, `{jobs}`, `{sigil}`, `{shell}`, `{nl}` | The account, the host, the number of background jobs, `$` or `#` for an administrator, `Nurt`, a line break. |
| `{red}`, `{green}`, `{yellow}`, `{blue}`, `{magenta}`, `{cyan}`, `{white}`, `{black}`, `{gray}`, `{gold}`, `{silver}`, `{bold}`, `{dim}`, `{reset}` | Colours and weight; nothing when the output has no colours. |

## A prompt from a function

A function gives the prompt when it is named `prompt`, is defined in the session or in the startup file, and `prompt "format"` has not been given. It receives the facts it declares as parameters (`code`, `dir`, `git`, `jobs`, `time`, `user`, `host`), and the text it returns is the prompt:

```text
define prompt(code: int) {
    evaluate "Nurt> "
}
```

A function that fails is reported once and the default prompt returns.

## Editing a line

The edit mode is `emacs` (default) or `vi`. A statement is complete when its brackets, texts and the pipe `|>` at the end of the line are closed; Enter before that inserts a line break, so a statement of many lines is edited as one. Ctrl-R searches the history backwards; the history is the file `history.txt` of the state directory. `Ctrl-_` takes back the last edit of the line. In the emacs mode `Alt-e` opens the line in the editor named by `VISUAL` or `EDITOR` (`vi`, `notepad` on Windows).

While a line is typed, the rest of the last line of the history with the same start stands behind the cursor in grey; the right arrow accepts it. The first word of a stage shows whether it runs something: a command of Nurt is gold and bold, a word of another shell, an alias, a function or a program of `PATH` is gold, and a word that runs nothing is red. When a line with such a word fails, the session names the word that was probably meant:

```text
Nurt /srv/app> cta notes.txt
nurt: `cta` is not a command or a program; did you mean `cat`?
```

## Completion and keys

`Tab` completes the word at once when one choice is left, completes the common start of several choices, and shows them in a menu with their meaning. The first word completes to commands, words of the session, aliases, functions and programs, a later word of a command to its parameters or to a path in quotes. A path with a space is put in quotes. The result of a program that is one text, such as that of `echo`, is written without a table.

`bind "key" action` takes a key written as `ctrl-x`, `alt-f`, `shift-tab`, `f5`, `up`, `ctrl-right` (`+` may replace `-`) and one of the actions: `accept`, `newline`, `clear-line`, `clear-screen`, `complete`, `history-search`, `history-previous`, `history-next`, `hint-accept`, `left`, `right`, `line-start`, `line-end`, `word-left`, `word-right`, `delete-word-left`, `delete-word-right`, `kill-line`, `kill-line-start`, `kill-word-left`, `kill-word-right`, `yank`, `undo`, `redo`, `edit-in-editor`, `cancel`, `eof` and `none`, or `insert "text"`.

## History references

A line of an interactive session may refer to an earlier line; the expanded line is written before it runs.

| Form | Meaning |
|---|---|
| `!!` | The last line. |
| `!$`, `!^`, `!*` | The last word, the first argument, and all arguments of the last line. |
| `!n`, `!-n` | The line number `n`, and the `n`th line back. |
| `!prefix`, `!?text?` | The last line that starts with `prefix`, or contains `text`. |
| `!-2:1`, `!!:2-3`, `!!:$` | Words of an event: `:n`, `:n-m`, `:n-`, `:^`, `:$`, `:*`. |
| `^old^new` | The last line with the first `old` replaced by `new`. |

References are read outside texts and comments; `\!` keeps the mark. A reference to a line that does not exist ends the line with an error and runs nothing.

## Completion of the arguments of other programs

The commands of the language complete from the catalog. For other programs the shell completes from rules. The shell brings rules for `git` (subcommands, branches, tags and remotes), `cargo`, `npm`, `docker`, `podman`, `systemctl`, `ssh`, `scp`, `sftp`, `man`, `which`, `sudo`, `mkdir` and `rmdir`; a declared rule that offers a word for the same place replaces them.

```text
complete git words: "status commit checkout"
complete git for: checkout args: git-branches
complete git flag: "--version" description: "Print the version"
complete ssh args: ssh-hosts
complete import "/usr/share/fish/vendor_completions.d/git.fish"
complete learn rg
complete list args: git-branches prefix: "ma"
```

## Forms of complete

| Form | Meaning |
|---|---|
| `complete`, `complete PROGRAM` | List the programs that have rules, or the rules of one program as declarations. |
| `complete PROGRAM [for: SUB] [flag: F] [words: "a b"] [args: SOURCE] [description: TEXT] [save: true]` | Declare rules. `for:` limits them to the place after the subcommand `SUB`; `words:` without `for:` are the words of the subcommand place; `save: true` appends the declaration to `init.nurt`. |
| `complete import PATH` | Read a file of completions of fish (`complete -c …`), or every `.fish` file of a directory. A statement that runs a command, has a condition other than `__fish_use_subcommand` and `__fish_seen_subcommand_from`, or erases is counted as skipped; nothing is run. |
| `complete learn PROGRAM`, `complete learn on\|off` | Read the flags of a program from `PROGRAM --help` now, or allow or forbid reading it while completing. |
| `complete remove PROGRAM` | Remove the rules of a program. |
| `complete list [words: "a b"] [args: SOURCE] [prefix: TEXT]` | Write the words that the sources give for a prefix. |

## Sources of arguments and the help of programs

The sources of `args:` are `files`, `directories`, `commands` (the programs of `PATH`), `git-branches`, `git-tags`, `git-remotes` (of the repository that holds the base directory), `ssh-hosts` (`~/.ssh/config` and `~/.ssh/known_hosts`) and `variables`. A word that starts with `$` completes to the names of the variables, and a text of a program completes to paths. An argument of a program without rules completes to the files of the directory.

When the word is a flag and the program has no rule, the shell runs `PROGRAM --help` once, for a program that is a file of a directory of `PATH`, without a terminal and without input, for at most two seconds, reads at most 256 KiB of the output and keeps the flags it finds. `complete learn off` turns that off.

## Comparison with fish and nushell

`tests/system/interactive-terminal/terminal_compare.py` types the same keys into every shell in an emulated terminal of 100 columns and reads the screen. Each shell starts without settings of the user. Measured on 30 December 2026 on Debian 13 with fish 4.0.2 and nushell 0.118.0; the cases were chosen by the authors of Nurt.

| Result | Nurt | fish | nushell |
|---|---|---|---|
| Cases passed, of 26 | 25 | 25 | 21 |
| Start to the first key, median | 44 ms | 31 ms | 12 ms |
| Key to its picture, median | 0.5 ms | 0.4 ms | 1.5 ms |

## Cases of the comparison

The cases cover suggestions from the history, `Tab`, colours, the search of the history, unfinished and pasted lines, Ctrl+C and Ctrl+Z, full-screen programs, the change of the window size, wide letters, words, undo of an edit, the prompt and `cd`. These cases differ:

| Case | Nurt | fish | nushell |
|---|---|---|---|
| `Tab` completes the subcommands of git | yes | yes | no |
| `Tab` completes the branches of the repository | yes | yes | no |
| A known and an unknown command have different colours while typing | yes | yes | no |
| A misspelled command is answered with the right name | yes | no | no |

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
