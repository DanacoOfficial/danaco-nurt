compgen -b | grep -c '^echo$'
compgen -k | grep -c '^if$'
compgen -A function | head -1
f() { :; }; compgen -A function
compgen -v | grep -c '^HOME$'
compgen -W 'ab ac bd' -- a
enable -n test; type test 2>&1 | head -1; enable test
