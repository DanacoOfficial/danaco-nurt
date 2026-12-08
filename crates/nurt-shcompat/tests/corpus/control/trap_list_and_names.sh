trap -l | head -3
trap 'x' SIGUSR1 2>&1
trap -p USR1
trap 'y' 0
trap -p EXIT
trap - EXIT
