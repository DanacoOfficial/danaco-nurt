a() { :; }
b() { echo "q's \"d\""; }
c() { case $1 in x) echo x;; *) echo other;; esac; }
d() { while read -r l; do echo "$l"; done < /dev/null; }
e() { ( subshell ); { group; }; }
g() { x=$(echo hi); y=`echo bye`; echo $((1+2)); }
h() { cat <<EOF
heredoc $1
EOF
}
declare -f a b c d e g h
