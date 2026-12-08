true | false | true
echo "${PIPESTATUS[@]}"
(exit 2) | (exit 3)
echo "${PIPESTATUS[0]} ${PIPESTATUS[1]} $?"
echo hi | cat > /dev/null
echo "${PIPESTATUS[@]}"
