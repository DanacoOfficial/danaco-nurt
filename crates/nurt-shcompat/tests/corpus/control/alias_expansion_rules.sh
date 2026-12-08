shopt -s expand_aliases
alias say='echo'
say one
alias two='say two'
two
alias chain='say '
alias word=chained
chain word
x=say
$x not_expanded 2>&1 | head -1
alias q='echo "quoted $1"'
q arg
