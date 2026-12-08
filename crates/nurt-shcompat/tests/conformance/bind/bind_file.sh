printf '%s\n' '# comment' 'set bell-style none' '"\C-a": kill-line' 'Control-b: abort' '' '$if mode=emacs' 'set mark-directories off' '$else' 'set mark-directories on' '$endif' '$if mode=vi' 'set enable-keypad on' '$endif' 'bogus line' 'set unknownvar 1' > rc
bind -f rc
echo st=$?
bind -V | grep -E 'bell|mark-dir|keypad'
bind -q kill-line
bind -q abort
