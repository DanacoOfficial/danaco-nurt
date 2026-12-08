set -e
! false | false
echo "negated pipeline ok"
! true | true
echo "not reached"
