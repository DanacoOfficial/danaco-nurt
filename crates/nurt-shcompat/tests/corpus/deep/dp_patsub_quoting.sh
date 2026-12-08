x=abc
echo "${x/b/[&]}" "${x/b/\&}" "${x/b/'&'}" "${x/b/\\&}"
y='&'; echo "${x/b/$y}" "${x/b/"$y"}"
echo ${x/b/[&]} ${x/b/\&} ${x/b/'&'}
echo "${x//[ac]/<&>}" "${x/#a/&&}" "${x/%c/&&}"
shopt -u patsub_replacement
echo "${x/b/[&]}" "${x/b/\&}" "${x/b/\\&}"
