trap 'echo parent' USR1
sh -c 'kill -USR1 $$'
echo "rc=$?"
