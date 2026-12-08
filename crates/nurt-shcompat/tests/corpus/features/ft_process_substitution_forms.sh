cat <(echo a) <(echo b)
echo <(true) | grep -c '^/dev/fd/'
f() { cat "$1"; }; f <(echo viafunc)
while read -r l; do echo "got $l"; done < <(echo x; echo y)
diff <(echo 1) <(echo 1) && echo same
cat > >(tr a-z A-Z) <<< "shout"; wait
