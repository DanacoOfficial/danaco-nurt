[ ! 1 -eq 2 ] && echo a; [ \( 1 -eq 1 \) -a \( 2 -eq 2 \) ] && echo b; [ ! \( 1 -eq 2 \) ] && echo c
