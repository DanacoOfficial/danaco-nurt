set -u
case $- in *u*) echo has_u;; esac
set +u
case $- in *u*) echo has_u;; *) echo no_u;; esac
