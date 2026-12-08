f() { local -; set -f; echo "inside: $-" | grep -c f; }; f; echo "outside: $-" | grep -c f
