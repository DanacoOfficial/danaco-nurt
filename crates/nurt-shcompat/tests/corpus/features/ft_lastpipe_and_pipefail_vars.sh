shopt -s lastpipe
echo hi | read v; echo "[$v]"
set -o pipefail
false | true; echo $?
echo "${PIPESTATUS[@]}"
true | false | true; echo "$? ${PIPESTATUS[*]}"
