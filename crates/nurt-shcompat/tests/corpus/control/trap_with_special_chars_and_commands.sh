trap 'echo "a b" "c"; echo $((1+1))' EXIT
trap "echo 'single' \"double\"" USR2
kill -USR2 $$
