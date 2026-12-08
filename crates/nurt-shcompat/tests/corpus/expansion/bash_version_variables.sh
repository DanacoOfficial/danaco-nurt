echo "${BASH_VERSINFO[0]}"
case "$BASH_VERSION" in 5.*) echo five;; esac
echo "${#BASH_VERSINFO[@]}"
echo "${BASH:+set}"
echo "$SHELL" | wc -c | tr -d ' ' | grep -c '^[0-9]'
