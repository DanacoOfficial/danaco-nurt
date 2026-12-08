printf '127.0.0.1 localhost lo\n10.0.0.2 beta alpha # comment\n10.0.0.3 beta\n' > hosts
HOSTFILE=$PWD/hosts
compgen -A hostname
compgen -A hostname -- a
