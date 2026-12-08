echo "$-" | tr -d 'hB' | grep -c . 
set -f
case "$-" in *f*) echo has_f;; esac
set +f
case "$-" in *f*) echo has_f;; *) echo no_f;; esac
