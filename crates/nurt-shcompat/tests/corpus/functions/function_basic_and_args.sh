f() { echo "$# [$1] [$2] [$*]"; }
f
f a
f a 'b c' d
f "" x
