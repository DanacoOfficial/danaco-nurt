set -u
echo 'echo "$x"; echo in_source' > inc.sh
. ./inc.sh
echo after
