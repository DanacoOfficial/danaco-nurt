readonly i=1
f() { for i in a; do echo "$i"; done; echo in_f; }
f
echo "after $?"
