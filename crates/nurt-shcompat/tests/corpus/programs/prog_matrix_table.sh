rows=3 cols=4
for ((r=1;r<=rows;r++)); do
  line=
  for ((c=1;c<=cols;c++)); do line+=$(printf '%4d' $((r*c))); done
  echo "$line"
done
printf '%-8s|%6s|%8s\n' name qty price; printf '%-8s|%6d|%8.2f\n' apple 3 1.5 pear 12 0.25
