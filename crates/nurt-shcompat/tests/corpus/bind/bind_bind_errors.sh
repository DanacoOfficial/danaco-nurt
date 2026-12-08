bind 'nosuch'
echo st=$?
bind '"unterminated: abort'
echo st=$?
bind '"\C-a": nosuchfunction'
echo st=$?
bind -q kill-line
bind 'set nosuchvar on'
echo st=$?
