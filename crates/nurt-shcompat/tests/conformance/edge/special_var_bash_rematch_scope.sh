f() { [[ abc =~ (b) ]]; }; f; echo "${BASH_REMATCH[1]}"
