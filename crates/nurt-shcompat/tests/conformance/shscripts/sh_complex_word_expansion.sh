f="a b"; set -- $f "$f" '$f'; echo $#
echo "${f#a }" ${f%b}
p=/usr/local/bin/tool.sh
echo "${p##*/} ${p%/*} ${p%.sh}"
x=ab; echo "${x}c" "$x"c "${x}${x}"
echo ${undefined_zz:-"quoted default"}
