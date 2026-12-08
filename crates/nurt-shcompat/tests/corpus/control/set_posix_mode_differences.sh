set -o posix
echo "${POSIXLY_CORRECT+set}"
f() { echo posix_f; }
f
set +o posix
