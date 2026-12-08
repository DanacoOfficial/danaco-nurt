complete -W 'a b c' -F fn -o nospace -o filenames -A shopt -X '!*.c' -P pre -S suf -G '*.x' -C cmd -abcdefgjksuv foo bar
complete -p
complete
