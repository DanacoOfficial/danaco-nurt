fn1() { :; }
complete -F fn1 cmd1
complete -F fn1 -o nospace cmd2
complete -p
declare -F fn1
