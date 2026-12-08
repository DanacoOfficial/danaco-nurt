count=0
while read -r line; do ((count++)); done < <(printf 'a\nb\nc\n')
echo $count
count=0
printf 'a\nb\nc\n' | while read -r line; do ((count++)); done
echo $count
