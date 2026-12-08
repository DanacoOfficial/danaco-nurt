x=0; [[ 1 -eq 2 && $((x=5)) -eq 5 ]]; echo $x; [[ 1 -eq 1 || $((x=6)) -eq 6 ]]; echo $x
