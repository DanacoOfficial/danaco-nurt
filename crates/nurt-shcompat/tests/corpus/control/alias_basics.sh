shopt -s expand_aliases
alias greet='echo hello'
greet world
alias | grep -c greet
alias greet
unalias greet
greet 2>&1 | head -1
alias a1='echo 1' a2='echo 2'
a1; a2
unalias -a
alias | wc -l | tr -d ' '
