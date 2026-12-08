shopt -s inherit_errexit
set -e
x=$(false; echo still)
echo "x=$x"
echo end
