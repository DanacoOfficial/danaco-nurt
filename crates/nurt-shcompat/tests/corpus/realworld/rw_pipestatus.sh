true | false | true; echo "${PIPESTATUS[@]}"
false; echo "${PIPESTATUS[@]}"
( exit 3 ) | ( exit 5 ); echo "${PIPESTATUS[@]} $?"
echo x | { read a; echo "$a ${PIPESTATUS[@]}"; }
