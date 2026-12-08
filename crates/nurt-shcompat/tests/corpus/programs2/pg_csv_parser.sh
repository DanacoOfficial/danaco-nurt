cat > data.csv <<'EOF'
name,age,city
alice,30,paris
bob,25,berlin
carol,41,rome
EOF
{ IFS=, read -r -a header
while IFS=, read -r -a row; do
  for i in "${!header[@]}"; do printf '%s=%s ' "${header[i]}" "${row[i]}"; done; echo
done; } < data.csv
awk_free_sum=0
while IFS=, read -r n a c; do [[ $a =~ ^[0-9]+$ ]] && awk_free_sum=$((awk_free_sum+a)); done < data.csv
echo "total age $awk_free_sum"
