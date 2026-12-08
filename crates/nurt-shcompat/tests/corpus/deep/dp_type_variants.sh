f() { :; }
alias a=true
shopt -s expand_aliases
type -t f a cd if ls nonexistent_zz
type -a echo | head -3 | sed 's#/.*bin/#/bin/#'
type f
type -p ls | sed 's#.*/##'
type -P cd; echo "rc=$?"
