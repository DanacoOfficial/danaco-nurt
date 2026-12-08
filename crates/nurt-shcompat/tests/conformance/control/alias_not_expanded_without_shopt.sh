alias a1='echo aliased'
a1 2>&1 | head -1
shopt -s expand_aliases
a1 2>&1 | head -1
