f() { echo in f; }
trap 'echo RETURN fired' RETURN
f
trap - RETURN
f
