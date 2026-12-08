echo data > >(cat)
sleep 0.1
printf 'a\nb\n' | tee >(wc -l > count.txt) > /dev/null
sleep 0.2
cat count.txt | tr -d ' '
