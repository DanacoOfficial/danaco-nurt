set -u
echo "${x-d}" "${x:-e}" "${x+set}" "${x:+set}"
echo "ok"
