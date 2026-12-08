paste <(echo a) <(echo b)
cat <(cat <(echo nested))
sort <(printf 'b\na\n') <(printf 'd\nc\n')
