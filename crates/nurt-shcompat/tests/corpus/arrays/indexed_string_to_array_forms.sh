s='a:b:c'
IFS=: read -ra parts <<< "$s"
declare -p parts
IFS=: parts2=($s)
declare -p parts2
echo "[$IFS]" | od -An -v -tx1 | tr -d " \n"; echo
