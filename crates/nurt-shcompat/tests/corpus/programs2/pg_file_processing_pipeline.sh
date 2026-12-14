printf '3 apple\n1 banana\n2 cherry\n1 date\n' > list.txt
sort -n list.txt | while read -r n w; do echo "$w:$n"; done
sort -k2 -r list.txt | head -2
cut -d' ' -f2 list.txt | tr a-z A-Z | paste -sd, -
wc -l < list.txt | tr -d ' '
