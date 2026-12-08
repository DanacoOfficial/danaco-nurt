type echo
type -t echo
type -t if
type -t ls | head -1
type -t nonexistent_xyz; echo "rc=$?"
f() { :; }
type -t f
type -a echo | head -2
type -p ls | head -1
type -P echo
alias zz=ls
shopt -s expand_aliases
type -t zz
