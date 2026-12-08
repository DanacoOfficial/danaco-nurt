x=1; cat <<'A'
$x
A
cat <<"B"
$x
B
cat <<\C
$x
C
