set -o | grep -E '^(errexit|nounset|pipefail|noglob|braceexpand)' | tr -s ' \t' ' '
set -o pipefail
set -o | grep pipefail | tr -s ' \t' ' '
set +o pipefail
set -o noglob
echo "$-" | grep -c f
set +o noglob
set -eu
echo "$-" | grep -o '[eu]' | sort | tr -d '\n'; echo
