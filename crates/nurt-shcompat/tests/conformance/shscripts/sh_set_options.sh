set -x 2>/dev/null; echo traced 2>/dev/null; set +x
set -- c a b; echo "$*"
set -f; set +f
case $- in *f*) echo f;; *) echo nof;; esac
set -eu; echo "$-" | grep -o '[eu]' | sort | tr -d '\n'; echo
