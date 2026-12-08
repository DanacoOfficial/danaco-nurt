f7() { a > o 2>&1; b < i; { c; } > o2; ( d ) 2> e; x=1 y=2 cmd arg; arr=(1 2 3); }
f8() { cat <<-'EOT'
	text $x
	EOT
}
f9() { inner() { echo i; }; inner; }
function f10 { echo ten; }
f11() { echo   spaced    words   'q  q'  "d  d"; }
f12() { if a; then if b; then c; fi; fi; }
f13() { a;
b;

c; }
f14() { echo $(date; echo x) `uname` ${v:-d} ${#v} $((1+2)); }
for n in f7 f8 f9 f10 f11 f12 f13 f14; do declare -f $n; echo "-----"; done
