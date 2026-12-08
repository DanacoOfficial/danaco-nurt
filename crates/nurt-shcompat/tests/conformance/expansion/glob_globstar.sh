mkdir -p t/a/b t/c
touch t/f1 t/a/f2 t/a/b/f3 t/c/f4
shopt -s globstar
echo t/**
echo t/**/f*
echo **/f3
shopt -u globstar
echo t/**/f*
