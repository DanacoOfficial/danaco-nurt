printf '2\n1\n3\n' | {
  PS3='> '
  select choice in start stop quit; do
    case $choice in start) echo "starting";; stop) echo "stopping";; quit) echo bye; break;; *) echo "invalid: $REPLY";; esac
  done
} 2>&1
