v='a  b   c'
printf '[%s]\n' $v
printf '[%s]\n' "$v"
touch f1 f2 f3
echo f*
echo f?
echo f[12]
echo f[!1]
echo '*'
echo "f*"
echo nomatch*
set -f
echo f*
set +f
