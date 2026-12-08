cat > app.conf <<'EOF'
# comment
name = my app
port=8080
  debug = true  
empty =
[section]
key=value with = sign
EOF
declare -A conf
while IFS= read -r line || [ -n "$line" ]; do
  [[ $line =~ ^[[:space:]]*(#|\[|$) ]] && continue
  key=${line%%=*}; val=${line#*=}
  key=${key//[[:space:]]/}
  val=${val#"${val%%[![:space:]]*}"}; val=${val%"${val##*[![:space:]]}"}
  conf[$key]=$val
done < app.conf
for k in $(printf '%s\n' "${!conf[@]}" | sort); do printf '%s=[%s]\n' "$k" "${conf[$k]}"; done
