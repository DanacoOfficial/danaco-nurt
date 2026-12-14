// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::completion::names
// Responsibility:   The fixed lists of names that bash offers for the actions of `complete`.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The fixed lists of names that bash offers for the actions of `complete`.

/// The names that `compgen -A signal` lists in bash on Linux.
pub(crate) const SIGNAL_NAMES: &[&str] = &[
    "EXIT",
    "SIGHUP",
    "SIGINT",
    "SIGQUIT",
    "SIGILL",
    "SIGTRAP",
    "SIGABRT",
    "SIGBUS",
    "SIGFPE",
    "SIGKILL",
    "SIGUSR1",
    "SIGSEGV",
    "SIGUSR2",
    "SIGPIPE",
    "SIGALRM",
    "SIGTERM",
    "SIGSTKFLT",
    "SIGCHLD",
    "SIGCONT",
    "SIGSTOP",
    "SIGTSTP",
    "SIGTTIN",
    "SIGTTOU",
    "SIGURG",
    "SIGXCPU",
    "SIGXFSZ",
    "SIGVTALRM",
    "SIGPROF",
    "SIGWINCH",
    "SIGIO",
    "SIGPWR",
    "SIGSYS",
    "SIGJUNK(32)",
    "SIGJUNK(33)",
    "SIGRTMIN",
    "SIGRTMIN+1",
    "SIGRTMIN+2",
    "SIGRTMIN+3",
    "SIGRTMIN+4",
    "SIGRTMIN+5",
    "SIGRTMIN+6",
    "SIGRTMIN+7",
    "SIGRTMIN+8",
    "SIGRTMIN+9",
    "SIGRTMIN+10",
    "SIGRTMIN+11",
    "SIGRTMIN+12",
    "SIGRTMIN+13",
    "SIGRTMIN+14",
    "SIGRTMIN+15",
    "SIGRTMAX-14",
    "SIGRTMAX-13",
    "SIGRTMAX-12",
    "SIGRTMAX-11",
    "SIGRTMAX-10",
    "SIGRTMAX-9",
    "SIGRTMAX-8",
    "SIGRTMAX-7",
    "SIGRTMAX-6",
    "SIGRTMAX-5",
    "SIGRTMAX-4",
    "SIGRTMAX-3",
    "SIGRTMAX-2",
    "SIGRTMAX-1",
    "SIGRTMAX",
    "DEBUG",
    "ERR",
    "RETURN",
];

/// The topics of `help` that `compgen -A helptopic` lists.
pub(crate) const HELP_TOPICS: &[&str] = &[
    "!",
    "%",
    "(( ... ))",
    ".",
    ":",
    "[",
    "[[ ... ]]",
    "alias",
    "bg",
    "bind",
    "break",
    "builtin",
    "caller",
    "case",
    "cd",
    "command",
    "compgen",
    "complete",
    "compopt",
    "continue",
    "coproc",
    "declare",
    "dirs",
    "disown",
    "echo",
    "enable",
    "eval",
    "exec",
    "exit",
    "export",
    "false",
    "fc",
    "fg",
    "for",
    "for ((",
    "function",
    "getopts",
    "hash",
    "help",
    "history",
    "if",
    "jobs",
    "kill",
    "let",
    "local",
    "logout",
    "mapfile",
    "popd",
    "printf",
    "pushd",
    "pwd",
    "read",
    "readarray",
    "readonly",
    "return",
    "select",
    "set",
    "shift",
    "shopt",
    "source",
    "suspend",
    "test",
    "time",
    "times",
    "trap",
    "true",
    "type",
    "typeset",
    "ulimit",
    "umask",
    "unalias",
    "unset",
    "until",
    "variables",
    "wait",
    "while",
    "{ ... }",
];

/// The names of the options of `set -o` that `compgen -A setopt` lists.
pub(crate) const SET_OPTION_NAMES: &[&str] = &[
    "allexport",
    "braceexpand",
    "emacs",
    "errexit",
    "errtrace",
    "functrace",
    "hashall",
    "histexpand",
    "history",
    "ignoreeof",
    "interactive-comments",
    "keyword",
    "monitor",
    "noclobber",
    "noexec",
    "noglob",
    "nolog",
    "notify",
    "nounset",
    "onecmd",
    "physical",
    "pipefail",
    "posix",
    "privileged",
    "verbose",
    "vi",
    "xtrace",
];

/// The variables that bash computes and lists with `compgen -v`.
pub(crate) const DYNAMIC_VARIABLES: &[&str] = &[
    "BASHOPTS",
    "BASHPID",
    "BASH_ALIASES",
    "BASH_ARGC",
    "BASH_ARGV",
    "BASH_ARGV0",
    "BASH_CMDS",
    "BASH_COMMAND",
    "BASH_LINENO",
    "BASH_LOADABLES_PATH",
    "BASH_MONOSECONDS",
    "BASH_SOURCE",
    "BASH_SUBSHELL",
    "COMP_WORDBREAKS",
    "DIRSTACK",
    "EPOCHREALTIME",
    "EPOCHSECONDS",
    "GROUPS",
    "HISTCMD",
    "LINENO",
    "OPTERR",
    "RANDOM",
    "SECONDS",
    "SHELL",
    "SHELLOPTS",
    "SRANDOM",
    "TERM",
    "_",
];

/// The arrays that bash computes and lists with `compgen -A arrayvar`.
pub(crate) const DYNAMIC_ARRAYS: &[&str] = &[
    "BASH_ALIASES",
    "BASH_ARGC",
    "BASH_ARGV",
    "BASH_CMDS",
    "DIRSTACK",
    "GROUPS",
];

/// The functions of the line editor that bash adds when it starts the editor:
/// before that `compgen -A binding` does not list them.
pub(crate) const BASH_FUNCTIONS: &[&str] = &[
    "alias-expand-line",
    "bash-vi-complete",
    "complete-command",
    "complete-filename",
    "complete-hostname",
    "complete-into-braces",
    "complete-username",
    "complete-variable",
    "dabbrev-expand",
    "display-shell-version",
    "dynamic-complete-history",
    "edit-and-execute-command",
    "glob-complete-word",
    "glob-expand-word",
    "glob-list-expansions",
    "history-and-alias-expand-line",
    "history-expand-line",
    "insert-last-argument",
    "magic-space",
    "possible-command-completions",
    "possible-filename-completions",
    "possible-hostname-completions",
    "possible-username-completions",
    "possible-variable-completions",
    "shell-backward-kill-word",
    "shell-backward-word",
    "shell-expand-line",
    "shell-forward-word",
    "shell-kill-word",
    "shell-transpose-words",
    "spell-correct-word",
    "vi-edit-and-execute-command",
];

/// The names of the functions of the line editor, as `bind -l` lists them.
const READLINE_FUNCTIONS: &str = "abort accept-line alias-expand-line arrow-key-prefix \
backward-byte backward-char backward-delete-char backward-kill-line backward-kill-word \
backward-word bash-vi-complete beginning-of-history beginning-of-line bracketed-paste-begin \
call-last-kbd-macro capitalize-word character-search character-search-backward clear-display \
clear-screen complete complete-command complete-filename complete-hostname complete-into-braces \
complete-username complete-variable copy-backward-word copy-forward-word copy-region-as-kill \
dabbrev-expand delete-char delete-char-or-list delete-horizontal-space digit-argument \
display-shell-version do-lowercase-version downcase-word dump-functions dump-macros \
dump-variables dynamic-complete-history edit-and-execute-command emacs-editing-mode \
end-kbd-macro end-of-history end-of-line exchange-point-and-mark execute-named-command \
export-completions fetch-history forward-backward-delete-char forward-byte forward-char \
forward-search-history forward-word glob-complete-word glob-expand-word glob-list-expansions \
history-and-alias-expand-line history-expand-line history-search-backward history-search-forward \
history-substring-search-backward history-substring-search-forward insert-comment \
insert-completions insert-last-argument kill-line kill-region kill-whole-line kill-word \
magic-space menu-complete menu-complete-backward next-history next-screen-line \
non-incremental-forward-search-history non-incremental-forward-search-history-again \
non-incremental-reverse-search-history non-incremental-reverse-search-history-again \
old-menu-complete operate-and-get-next overwrite-mode possible-command-completions \
possible-completions possible-filename-completions possible-hostname-completions \
possible-username-completions possible-variable-completions previous-history \
previous-screen-line print-last-kbd-macro quoted-insert re-read-init-file redraw-current-line \
reverse-search-history revert-line self-insert set-mark shell-backward-kill-word \
shell-backward-word shell-expand-line shell-forward-word shell-kill-word shell-transpose-words \
skip-csi-sequence spell-correct-word start-kbd-macro tab-insert tilde-expand transpose-chars \
transpose-words tty-status undo universal-argument unix-filename-rubout unix-line-discard \
unix-word-rubout upcase-word vi-append-eol vi-append-mode vi-arg-digit vi-bWord \
vi-back-to-indent vi-backward-bigword vi-backward-word vi-bword vi-change-case vi-change-char \
vi-change-to vi-char-search vi-column vi-complete vi-delete vi-delete-to vi-eWord \
vi-edit-and-execute-command vi-editing-mode vi-end-bigword vi-end-word vi-eof-maybe vi-eword \
vi-fWord vi-fetch-history vi-first-print vi-forward-bigword vi-forward-word vi-fword \
vi-goto-mark vi-insert-beg vi-insertion-mode vi-match vi-movement-mode vi-next-word \
vi-overstrike vi-overstrike-delete vi-prev-word vi-put vi-redo vi-replace vi-rubout vi-search \
vi-search-again vi-set-mark vi-subst vi-tilde-expand vi-undo vi-unix-word-rubout vi-yank-arg \
vi-yank-pop vi-yank-to yank yank-last-arg yank-nth-arg yank-pop";

/// Returns the names of the functions of the line editor in the order of
/// `bind -l`.
pub(crate) fn readline_functions() -> Vec<&'static str> {
    READLINE_FUNCTIONS.split_whitespace().collect()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
