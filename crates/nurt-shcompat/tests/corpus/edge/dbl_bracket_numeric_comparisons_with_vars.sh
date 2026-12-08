a=5; b=10; [[ a -lt b ]] && echo 1; [[ $a -lt $b ]] && echo 2; [[ $a < $b ]] && echo 3 || echo 4
