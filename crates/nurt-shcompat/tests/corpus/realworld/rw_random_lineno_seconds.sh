echo $((RANDOM >= 0 && RANDOM < 32768))
RANDOM=5; a=$RANDOM; RANDOM=5; b=$RANDOM; [ $a = $b ] && echo repeatable
echo $LINENO
SECONDS=10; echo $((SECONDS >= 10))
