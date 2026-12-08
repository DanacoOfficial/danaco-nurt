f() { echo in_f; } > f_out.txt
f
cat f_out.txt
g() { cat; }
echo piped | g
g < f_out.txt
