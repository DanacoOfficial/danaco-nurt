f() { echo in_f; exit 4; echo no; }
( f ); echo "sub rc=$?"
f; echo not_reached
