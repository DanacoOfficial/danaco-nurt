declare -A person=([name]=Ann [age]=31)
printf '{'; first=1
for k in $(printf '%s\n' "${!person[@]}" | sort); do
  (( first )) || printf ', '; first=0
  v=${person[$k]}; [[ $v =~ ^[0-9]+$ ]] && printf '"%s": %s' "$k" "$v" || printf '"%s": "%s"' "$k" "$v"
done
printf '}\n'
