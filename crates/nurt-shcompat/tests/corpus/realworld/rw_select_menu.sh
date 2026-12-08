PS3='pick> '
select item in alpha beta gamma; do
  echo "chose $item ($REPLY)"
  [ -n "$item" ] && break
done <<< $'9\n2\n'
