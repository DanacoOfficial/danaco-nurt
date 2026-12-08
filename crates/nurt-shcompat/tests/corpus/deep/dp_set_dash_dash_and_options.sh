set -- -a -b
echo "$#"
set -- -- x
echo "$#:$1"
set +- 2>&1; echo "rc=$?"
set -o 2>&1 | head -1 | cut -c1-12
set +o 2>&1 | head -1 | cut -c1-12
