set -- x 'y z'
for i; do printf '[%s]' "$i"; done; echo
f() { for a; do printf '<%s>' "$a"; done; echo; }
f 1 2 3
