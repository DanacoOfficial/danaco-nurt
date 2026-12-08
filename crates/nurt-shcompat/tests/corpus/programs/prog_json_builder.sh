json_escape() { local s=$1; s=${s//\\/\\\\}; s=${s//\"/\\\"}; s=${s//$'\n'/\\n}; s=${s//$'\t'/\\t}; printf '%s' "$s"; }
declare -A obj=([name]='Bob "B"' [note]=$'line1\nline2')
first=1; printf '{'
for k in $(printf '%s\n' "${!obj[@]}" | sort); do ((first)) || printf ','; first=0; printf '"%s":"%s"' "$k" "$(json_escape "${obj[$k]}")"; done
printf '}\n'
