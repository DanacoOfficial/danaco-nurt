set -e
false | true
echo "pipeline status is of the last command"
true | false
echo "not reached"
