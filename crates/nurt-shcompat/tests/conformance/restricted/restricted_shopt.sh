shopt restricted_shell
echo status=$?
shopt -u restricted_shell
echo status=$?
shopt -s restricted_shell
echo status=$?
shopt -q restricted_shell && echo yes
