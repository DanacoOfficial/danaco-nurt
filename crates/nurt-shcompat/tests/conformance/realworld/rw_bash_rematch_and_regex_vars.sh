re='^([a-z]+)-([0-9]+)$'
if [[ "abc-123" =~ $re ]]; then echo "${BASH_REMATCH[1]} ${BASH_REMATCH[2]} ${#BASH_REMATCH[@]}"; fi
[[ "x" =~ $re ]] || echo nomatch
[[ "aXb" =~ a.b ]] && echo dot
[[ "a.b" =~ a\.b ]] && echo escaped
