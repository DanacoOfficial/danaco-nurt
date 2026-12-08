readonly r=1
readonly -p | grep ' r='
readonly r2
declare -p r2
echo "[${r2-unset}]"
r2=x 2>&1
echo "rc=$?"
unset r 2>&1
echo "rc=$?"
