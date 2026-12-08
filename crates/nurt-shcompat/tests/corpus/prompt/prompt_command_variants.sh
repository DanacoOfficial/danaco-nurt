PROMPT_COMMAND='echo pc'
true
PROMPT_COMMAND=('echo one' 'echo two')
true
PROMPT_COMMAND=()
true
unset PROMPT_COMMAND
true
