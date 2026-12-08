shopt -s expand_aliases
alias sayhi='echo hi'
f() { sayhi; }
f
alias sayhi='echo changed'
f
sayhi
