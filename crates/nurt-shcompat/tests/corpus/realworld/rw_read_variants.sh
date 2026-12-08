printf 'a b c\nd e f\n' > in.txt
while IFS=' ' read -r x y rest; do echo "$x|$y|$rest"; done < in.txt
IFS=: read -r a b <<< "1:2:3"; echo "$a $b"
read -r -n 3 chunk <<< "abcdef"; echo "$chunk"
read -r -d '' all < in.txt; echo "${#all}"
read -a arr <<< "p q r"; echo "${arr[1]} ${#arr[@]}"
printf 'no newline' | { read -r l; echo "rc=$? l=$l"; }
