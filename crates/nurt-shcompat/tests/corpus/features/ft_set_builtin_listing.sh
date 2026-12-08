a=1; b='two words'
set | grep -E '^(a|b)='
set -o | grep -E '^(noglob|errexit) '
set +o | grep -E 'noglob|errexit'
shopt -p nullglob extglob
shopt -s nullglob; shopt nullglob
shopt -q nullglob; echo "rc=$?"
shopt -q nosuchopt 2>&1; echo "rc=$?"
