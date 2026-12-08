echo "$(echo "$(echo "$(echo deep)")")"
x=$(echo $(echo a) $(echo b)); echo "$x"
echo $(echo "a   b") "$(echo "a   b")"
echo "$(printf 'x\n\n\n')end"
echo `echo \`echo nested\``
y=$(cat <<EOF
heredoc in subst $((1+1))
EOF
); echo "$y"
