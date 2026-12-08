set -e
f() { false; echo in_f; }
if f; then echo yes; fi
echo done
