f() { caller; caller 0; caller 1; echo "rc=$?"; }
g() { f; }
g
caller; echo "rc=$?"
