setvar() { local -n ref=$1; ref=$2; }
setvar target 42; echo "$target"
getlen() { local -n arr=$1; echo ${#arr[@]}; }
xs=(1 2 3); getlen xs
