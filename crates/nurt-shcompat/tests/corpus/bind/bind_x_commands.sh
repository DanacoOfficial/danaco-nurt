bind -x '"\C-t":echo hi'
echo st=$?
bind -X
bind -x '"\C-u":  echo "two words"'
bind -X
bind -x 'bad'
echo st=$?
bind -x '"\C-t"'
echo st=$?
bind -x '"unterminated:cmd'
echo st=$?
