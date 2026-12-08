echo "a\$b" 'c\d' "e\\f" "g\"h" "i\`j" "k\lm"
echo a\ b "c\
d"
echo $'\\' $'\'' $'\"' $'a\x2fb' $'é' $'\cA' | od -c | head -3
