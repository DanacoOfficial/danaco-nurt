cat <<A | tr a-z A-Z
one
A
cat <<A && cat <<B
first
A
second
B
{ cat; } <<EOF
group
EOF
( cat ) <<EOF
sub
EOF
if cat <<EOF
cond
EOF
then echo yes; fi
