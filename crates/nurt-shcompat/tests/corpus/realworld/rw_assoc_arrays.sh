declare -A age=([alice]=30 [bob]=25)
age[carol]=41
for k in "${!age[@]}"; do echo "$k=${age[$k]}"; done | sort
echo "${#age[@]}"
unset 'age[bob]'
echo "${!age[@]}" | tr ' ' '\n' | sort | tr '\n' ' '; echo
[[ -v age[alice] ]] && echo has_alice
[[ -v age[zed] ]] || echo no_zed
