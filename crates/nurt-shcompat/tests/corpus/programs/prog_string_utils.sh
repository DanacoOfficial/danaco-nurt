trim() { local s=$1; s="${s#"${s%%[![:space:]]*}"}"; s="${s%"${s##*[![:space:]]}"}"; printf '%s' "$s"; }
reverse() { local s=$1 out= i; for ((i=${#s}-1; i>=0; i--)); do out+=${s:i:1}; done; printf '%s' "$out"; }
is_palindrome() { [ "$1" = "$(reverse "$1")" ]; }
echo "[$(trim '   hello world  ')]"
echo "$(reverse abcdef)"
for w in level hello racecar; do is_palindrome "$w" && echo "$w yes" || echo "$w no"; done
s="The Quick Brown Fox"; echo "${s,,}"; echo "${s^^}"
IFS=' ' read -r -a words <<< "$s"; echo "${#words[@]} words; last=${words[-1]}"
join_by() { local IFS=$1; shift; echo "$*"; }; join_by , "${words[@]}"
