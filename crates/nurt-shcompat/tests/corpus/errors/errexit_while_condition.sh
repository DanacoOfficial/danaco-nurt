set -e
n=0
while [ $n -lt 2 ]; do n=$((n+1)); done
while false; do :; done
echo "loops done $n"
