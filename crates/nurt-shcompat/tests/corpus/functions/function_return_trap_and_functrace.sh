set -T
f() { trap 'echo ret' RETURN; echo in f; }
f
set +T
