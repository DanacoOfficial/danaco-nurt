echo ${#} ${#-} ${#?}
echo "${!}" 2>&1 | head -1
echo ${a:?} 2>&1 | head -1; echo "rc=$?"
echo ${a?msg} 2>&1 | head -1
x=; echo ${x:?empty_msg} 2>&1 | head -1
echo ${1:-d} ${2:-e}
echo "${@:-none}" "${*:-none}"
