rev() { local s=$1 r= i; for ((i=${#s}-1; i>=0; i--)); do r+=${s:i:1}; done; printf '%s' "$r"; }
rev hello; echo
for w in level hello racecar abba abc; do [[ $w == "$(rev $w)" ]] && echo "$w yes" || echo "$w no"; done
