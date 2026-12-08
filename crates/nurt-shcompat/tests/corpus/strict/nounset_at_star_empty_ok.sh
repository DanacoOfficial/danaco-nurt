set -u
set --
echo "$@" "$*"
for x in "$@"; do echo no; done
echo ok
