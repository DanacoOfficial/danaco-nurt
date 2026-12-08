exec 2>&1; f() { echo in; }; set -x; f; (echo sub); set +x
