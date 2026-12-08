[[ abc =~ (b) ]]; echo "${BASH_REMATCH[1]}"; [[ abc =~ (x) ]]; echo "rc=$? [${BASH_REMATCH[1]-unset}]"
