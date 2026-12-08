shopt -s expand_aliases
alias ll='echo long'
alias g='echo'
ll
g hi
alias | sort
unalias ll; type ll 2>&1 | head -1
