coproc C { cat; }; echo hello >&"${C[1]}"; exec {C[1]}>&-; read -r line <&"${C[0]}"; echo "got: $line"; wait
