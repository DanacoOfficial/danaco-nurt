set -e
until true; do :; done
echo "until ok"
until false; do break; done
echo "end"
