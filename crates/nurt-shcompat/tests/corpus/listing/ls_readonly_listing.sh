readonly RA=1 RB='x y'
readonly -p | grep -E ' (RA|RB)='
declare -r RC; readonly -p | grep ' RC'
