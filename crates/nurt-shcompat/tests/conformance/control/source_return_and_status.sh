printf 'echo before\nreturn 7\necho after\n' > r.sh
. ./r.sh
echo "rc=$?"
printf 'false\n' > f.sh
. ./f.sh
echo "rc=$?"
