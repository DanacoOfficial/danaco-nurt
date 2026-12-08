coproc BC { cat; }
echo 42 >&"${BC[1]}"
read -r r <&"${BC[0]}"
echo "$r"
exec {BC[1]}>&-
wait $BC_PID
