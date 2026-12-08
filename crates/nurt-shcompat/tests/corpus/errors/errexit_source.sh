set -e
printf 'echo in source\nfalse\necho "not reached in source"\n' > inc.sh
. ./inc.sh
echo "not reached"
