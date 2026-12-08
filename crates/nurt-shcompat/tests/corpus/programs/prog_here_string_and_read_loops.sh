IFS=: read -r user pass uid rest <<< "alice:x:1001:more:fields"; echo "$user $uid [$rest]"
while IFS=, read -r name age; do printf '%s is %d\n' "$name" "$age"; done <<< $'bob,30\ncarol,25'
