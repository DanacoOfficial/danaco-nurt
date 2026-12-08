echo 'echo in source; return 4; echo not reached' > inc.sh
. ./inc.sh
echo "rc=$?"
