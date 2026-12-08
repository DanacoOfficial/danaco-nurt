sleep 0.2 &
jobs > jobs.txt
sed 's/[0-9][0-9]*/N/g' jobs.txt
wait
jobs
echo "rc=$?"
