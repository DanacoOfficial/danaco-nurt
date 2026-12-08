cat <<EOF > hd.txt
to file
EOF
cat hd.txt
cat <<EOF >> hd.txt
appended
EOF
cat hd.txt
cat 3<<EOF <&3
fd three
EOF
