printf 'abc\n' > rw.txt
exec 5<>rw.txt
read -u 5 a; echo "$a"
echo more >&5
exec 5>&-
cat rw.txt
echo x &>> both.txt; echo y &>> both.txt; cat both.txt
