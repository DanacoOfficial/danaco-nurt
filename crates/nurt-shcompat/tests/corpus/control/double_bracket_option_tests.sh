set -e
[[ -o errexit ]] && echo e_on
set +e
[[ -o errexit ]] || echo e_off
[[ -o nosuchopt ]]; echo "rc=$?"
shopt -s nullglob
[[ -R x ]] 2>&1; echo "rc=$?"
