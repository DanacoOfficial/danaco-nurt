set -Z 2>/dev/null
echo "Z $?"
set -o nosuchoption 2>/dev/null
echo "o $?"
set +o nosuchoption 2>/dev/null
echo "plus o $?"
set -o 2>/dev/null >/dev/null
echo "bare o $?"
