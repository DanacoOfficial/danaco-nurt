bind -u abort
bind -q abort
echo st=$?
bind -u nosuch
echo st=$?
bind -r '\C-a'
bind -q beginning-of-line
bind -r '\C-q'
echo st=$?
bind -r 'nokey'
echo st=$?
