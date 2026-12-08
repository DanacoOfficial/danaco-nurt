a='x y'; b=
echo "$a" $b '' "z"
[[ -n $a ]]
(( 1 + 1 ))
for i in 1 2; do :; done
case $a in x*) :;; esac
f() { local v=1; return 0; }
f
v=$(echo sub)
echo $'tab\t'
