printf 'a\nb\n' > in.txt
cat < in.txt
while read -r l; do echo "got $l"; done < in.txt
wc -l < in.txt | tr -d ' '
