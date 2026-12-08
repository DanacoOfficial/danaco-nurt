printf '[%s]\n' $(echo a  b   c)
printf '[%s]\n' "$(echo a  b   c)"
printf '[%s]\n' $(printf 'x\ny\n')
printf '[%s]\n' $(echo) end
