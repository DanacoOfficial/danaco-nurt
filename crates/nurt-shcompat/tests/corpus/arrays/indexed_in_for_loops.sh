a=(a 'b c' d)
for x in "${a[@]}"; do echo "[$x]"; done
for x in ${a[@]}; do echo "[$x]"; done
for i in "${!a[@]}"; do echo "$i:${a[i]}"; done
