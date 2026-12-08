exec 10>ten.txt; echo hi >&10; exec 10>&-; cat ten.txt
exec 11<<<"line"; read -u 11 v; echo "$v"; exec 11<&-
echo x 1>&2 2>/dev/null
exec 12>&1; echo viafd12 >&12; exec 12>&-
: 20>&1; echo "rc=$?"
