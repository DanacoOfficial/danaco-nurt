n=0
printf 'a\nb\nc\n' | while read -r l; do n=$((n+1)); done
echo "n=$n"
n=0
while read -r l; do n=$((n+1)); done < <(printf 'a\nb\nc\n')
echo "n=$n"
shopt -s lastpipe
printf 'a\nb\n' | while read -r l; do n=$((n+10)); done
echo "n=$n"
