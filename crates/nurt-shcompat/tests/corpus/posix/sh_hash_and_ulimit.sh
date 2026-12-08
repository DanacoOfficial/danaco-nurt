hash -r
ls > /dev/null
hash | head -1 | grep -c ls
ulimit -c > /dev/null; echo "rc=$?"
