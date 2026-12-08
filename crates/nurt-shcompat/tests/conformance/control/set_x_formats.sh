exec 2>&1
set -x
echo 'a b' "c d" $'e\tf'
x='sp ace'
echo $x "$x"
for i in 1 2; do echo $i; done
[[ a == a ]]
(( 1 + 1 ))
set +x
