set -o noglob
state=$(set +o | grep noglob)
echo "$state"
set +o noglob
eval "$state"
echo *
