eval 'x=1; y=$x'; echo $y
cmd='echo "a  b"'; eval $cmd; eval "$cmd"
printf 'v=sourced\n' > s.sh; . ./s.sh; echo $v
echo 'return 5' > r.sh; . ./r.sh; echo "rc=$?"
