set -e
f() { false; echo not_here; }
(f) || echo f_failed
echo next
f
echo not_reached
