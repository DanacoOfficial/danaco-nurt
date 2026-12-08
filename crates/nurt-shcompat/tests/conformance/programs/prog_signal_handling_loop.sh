count=0
trap 'count=$((count+1)); echo "got USR1 ($count)"' USR1
trap 'echo "exiting with count=$count"' EXIT
for i in 1 2 3; do kill -USR1 $$; done
echo "loop done"
