RANDOM=7; a=$RANDOM; b=$RANDOM; RANDOM=7; c=$RANDOM; d=$RANDOM; [ "$a $b" = "$c $d" ] && echo repeatable
