for i in 1 2 3; do for j in 1 2 3; do [ $j = 2 ] && break 2; echo "$i$j"; done; done
