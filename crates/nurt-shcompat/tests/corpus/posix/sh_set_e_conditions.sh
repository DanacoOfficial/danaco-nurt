set -e
false || echo or_ok
if false; then :; fi
! false
false && true
echo reached
f() { false; echo in_f; }
f || echo f_failed
echo end
