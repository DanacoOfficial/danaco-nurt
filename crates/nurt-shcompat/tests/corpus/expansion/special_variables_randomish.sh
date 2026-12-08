RANDOM=42
a=$RANDOM
RANDOM=42
b=$RANDOM
[ "$a" = "$b" ] && echo same_seed
echo $((RANDOM < 32768))
echo "${SECONDS}" | grep -c '^[0-9]*$'
echo "${EPOCHSECONDS}" | grep -c '^[0-9][0-9]*$'
