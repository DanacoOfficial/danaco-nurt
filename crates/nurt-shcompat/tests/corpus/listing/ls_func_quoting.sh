f() { echo 'single' "double $x" $'ansi\n' a\ b "it's" '"q"'; }
declare -f f
