V=outer
V=inner env | grep '^V='
echo $V
f() { echo "in f: $V"; }
V=temp f
echo "after: $V"
V=x eval 'echo $V'
V=y source /dev/null; echo "[$V]"
