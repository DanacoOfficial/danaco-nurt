msg="line1
line2
line3"
echo "${#msg}"
while IFS= read -r l; do echo "> $l"; done <<< "$msg"
arr=($msg); echo "${#arr[@]}"
readarray -t lines <<< "$msg"; echo "${lines[1]}"
echo "${msg%%$'\n'*}"; echo "${msg##*$'\n'}"
