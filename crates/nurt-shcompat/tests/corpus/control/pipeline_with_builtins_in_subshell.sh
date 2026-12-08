x=outer
echo a | { x=inner; cat; }
echo "$x"
shopt -s lastpipe 2>/dev/null
set +m 2>/dev/null
echo b | { read -r y; }
echo "[$y]"
