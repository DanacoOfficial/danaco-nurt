set -e
printf 'false\necho in_source\n' > s.sh
. ./s.sh
echo no
