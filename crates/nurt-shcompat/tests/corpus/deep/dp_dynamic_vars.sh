echo $((UID == $(id -u)))
echo $((EUID == UID))
echo "${#GROUPS[@]}" | grep -c '^[0-9]*$'
echo "$OSTYPE" | grep -c .
echo "${BASH_VERSINFO[0]}" | grep -c '^[0-9]*$'
echo "$((EPOCHSECONDS > 1600000000))"
echo "$EPOCHREALTIME" | grep -c '^[0-9]*[.][0-9]*$'
echo $(( $(date +%s) - EPOCHSECONDS < 5 ))
echo "${HOSTNAME:+set}"
echo "$HOSTTYPE" | grep -c .
