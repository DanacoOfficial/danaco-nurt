set -e
{ false; echo "inside"; } && echo "and branch"
echo "after"
