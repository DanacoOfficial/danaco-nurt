cat <<< "a b"
cat <<< 'single $x'
x=1; cat <<< "$x $((x+1))"
cat <<< $'a\tb'
cat <<< ""
tr a-z A-Z <<< "multi
line"
