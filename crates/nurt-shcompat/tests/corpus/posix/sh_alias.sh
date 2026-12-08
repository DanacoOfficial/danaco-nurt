alias hi='echo hello'
hi
alias hi
unalias hi
alias | grep -c '^hi'
