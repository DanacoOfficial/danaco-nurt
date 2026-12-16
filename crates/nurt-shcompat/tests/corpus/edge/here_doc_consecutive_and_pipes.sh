cat <<A | wc -l | tr -d ' '
1
2
A
cat <<B | tr a-z A-Z
bb
B
