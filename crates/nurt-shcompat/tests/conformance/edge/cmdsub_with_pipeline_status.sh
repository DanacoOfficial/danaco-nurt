v=$(false | true); echo $?; set -o pipefail; v=$(false | true); echo $?
