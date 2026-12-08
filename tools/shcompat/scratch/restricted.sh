while IFS= read -r cmd; do
  echo "--- $cmd"
  /usr/bin/bash -r -c "$cmd" 2>&1
  echo "rc=$?"
done <<'EOF'
cd /; echo after
PATH=x; echo after
unset PATH; echo after
SHELL=/bin/x; echo after
ENV=x; echo after
BASH_ENV=x; echo after
HISTFILE=x; echo after
SHELLOPTS=x; echo after
export PATH=x; echo after
readonly PATH; echo after
declare PATH=x; echo after
/bin/ls; echo after
./x; echo after
ls /; echo after
echo a > f; echo after
echo a >> f; echo after
echo a >| f; echo after
echo a &> f; echo after
cat <> f; echo after
echo a >&2; echo after
echo a 2>&1; echo after
exec 3> f; echo after
exec ls; echo after
. /etc/profile; echo after
source /etc/profile; echo after
hash -p /bin/ls ls; echo after
command -p ls /; echo after
enable -n echo; echo after
enable -f x y; echo after
set +r; echo after
set +o restricted; echo after
shopt -u restricted_shell; echo after
shopt restricted_shell; echo after
echo $-; echo after
set -o | grep restricted
exit 3
type /bin/ls; echo after
command /bin/ls; echo after
builtin cd /; echo after
eval 'cd /'; echo after
f() { cd /; }; f; echo after
echo a | /bin/cat; echo after
$(echo ls); echo after
echo hi
EOF
