: > empty.txt
wc -c < empty.txt | tr -d ' '
echo data > t.txt
: > t.txt
wc -c < t.txt | tr -d ' '
> t2.txt
test -f t2.txt && echo created
