echo <(true) | grep -c '^/dev/fd/'
f() { echo "arg: $1" | grep -c '^arg: /dev/fd/'; }
f <(true)
x=<(true)
echo "$x" | grep -c '^<'
