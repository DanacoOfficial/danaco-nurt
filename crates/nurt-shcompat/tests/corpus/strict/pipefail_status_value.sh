set -o pipefail
false | true; echo $?
true | false | true; echo $?
(exit 3) | (exit 4) | true; echo $?
set +o pipefail
false | true; echo $?
