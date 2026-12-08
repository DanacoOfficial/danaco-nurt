printf 'a 1\nb 2\nc 3\n' > data
while read k v; do echo "$k=$v"; done < data
sum=0; while read k v; do sum=$((sum + v)); done < data; echo $sum
cnt=0; cat data | while read l; do cnt=$((cnt+1)); done; echo $cnt
