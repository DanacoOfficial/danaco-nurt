a=hello
ptr=a
echo "${!ptr:1:3}" "${!ptr^^}" "${!ptr/l/L}" "${!ptr#h}" "${!ptr:-d}" "${#ptr}"
unset z
ptr=z
echo "${!ptr:-default}"
