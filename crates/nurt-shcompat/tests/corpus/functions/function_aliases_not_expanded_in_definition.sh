shopt -s expand_aliases
alias say='echo aliased'
f() { say hello; }
unalias say
f 2>&1 | head -1
