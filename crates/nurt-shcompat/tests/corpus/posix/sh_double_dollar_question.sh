echo $$ $$ | awk '{print ($1 == $2)}'
true
echo "[$?]"
