declare -p BASH_VERSINFO 2>&1 | cut -c1-30
declare -p PIPESTATUS
declare -p FUNCNAME 2>&1
declare -p BASH_ARGC 2>&1 | head -1
declare -p RANDOM SECONDS 2>&1 | cut -c1-14
