trap 'echo a' EXIT
trap 'echo b' USR1 USR2
trap -p
trap -p USR1
trap - USR1
trap -p
