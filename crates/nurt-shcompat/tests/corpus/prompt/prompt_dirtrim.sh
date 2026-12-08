mkdir -p a/b/c/d
cd a/b/c/d
PS1='\w> '
PROMPT_DIRTRIM=2
true
PROMPT_DIRTRIM=1
true
PROMPT_DIRTRIM=4
true
PROMPT_DIRTRIM=0
true
PROMPT_DIRTRIM=x
true
unset PROMPT_DIRTRIM
true
