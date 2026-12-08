f() { echo $((1/0)); echo in_f; }
f
echo "after $?"
