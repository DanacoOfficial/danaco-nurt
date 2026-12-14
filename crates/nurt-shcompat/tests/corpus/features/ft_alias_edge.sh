shopt -s expand_aliases
alias e='echo'
e a
alias e2='e b;'
e2 c
alias ls_='ls -d'
alias | wc -l | tr -d ' '
unalias -a; alias | wc -l | tr -d ' '
