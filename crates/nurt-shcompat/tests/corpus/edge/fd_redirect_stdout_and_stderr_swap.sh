f() { echo out; echo err >&2; }; f 3>&1 1>&2 2>&3 3>&- | cat
