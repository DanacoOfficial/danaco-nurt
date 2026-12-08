items=(apple:3:0.5 pear:10:0.25)
total=0
{
  printf '%-10s %5s %8s\n' ITEM QTY PRICE
  for it in "${items[@]}"; do IFS=: read -r n q p <<< "$it"; printf '%-10s %5d %8.2f\n' "$n" "$q" "$p"; done
} | cat
