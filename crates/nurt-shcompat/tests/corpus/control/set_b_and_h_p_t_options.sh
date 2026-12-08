set -h; echo "$-" | grep -c h
set +h; echo "$-" | grep -c h
set -t 2>&1 | head -1
