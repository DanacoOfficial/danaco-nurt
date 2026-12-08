f() { echo out; echo err >&2; }
f &> both.txt
sort both.txt
f &>> both.txt
sort both.txt | uniq -c | sed 's/^ *//'
f >& both2.txt
sort both2.txt
