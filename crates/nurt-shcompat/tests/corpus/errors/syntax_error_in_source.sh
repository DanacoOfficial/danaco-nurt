echo 'if then fi' > bad.sh
. ./bad.sh
echo "rc=$?"
echo "continues"
