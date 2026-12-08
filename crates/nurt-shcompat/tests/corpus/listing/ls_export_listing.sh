export ZA=1 ZB='two words'
export -p | grep -E ' (ZA|ZB)='
export ZC
export -p | grep ' ZC'
declare -x ZD=4; export -p | grep ' ZD='
