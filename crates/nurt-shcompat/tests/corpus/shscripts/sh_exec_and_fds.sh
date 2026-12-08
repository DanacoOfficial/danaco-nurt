exec 3<<EOF
line1
line2
EOF
read a <&3; read b <&3; echo "$a $b"
exec 3<&-
exec 4>&1; echo via4 >&4; exec 4>&-
