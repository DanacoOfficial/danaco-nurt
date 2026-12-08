bind -m nosuch -p
echo st=$?
bind -m nosuch 'a: abort'
echo st=$?
