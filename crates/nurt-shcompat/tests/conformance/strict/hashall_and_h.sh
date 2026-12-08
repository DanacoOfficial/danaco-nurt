set +h
case $- in *h*) echo h;; *) echo noh;; esac
set -h
case $- in *h*) echo h;; *) echo noh;; esac
