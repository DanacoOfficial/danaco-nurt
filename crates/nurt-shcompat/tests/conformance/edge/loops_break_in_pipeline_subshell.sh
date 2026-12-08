printf '1\n2\n3\n' | while read -r n; do [ $n = 2 ] && break; echo $n; done
