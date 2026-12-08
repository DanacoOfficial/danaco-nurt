rot() { local s=$1 out= c i o; for ((i=0;i<${#s};i++)); do c=${s:i:1}; if [[ $c == [a-z] ]]; then printf -v o '%d' "'$c"; out+=$(printf "\\x$(printf %x $(( (o - 97 + 13) % 26 + 97 )))"); else out+=$c; fi; done; printf '%s\n' "$out"; }
rot "hello, world"
rot "$(rot "hello, world")"
