echo [$HISTSIZE][$HISTFILESIZE][$HISTCMD][$HISTCONTROL]
echo "[${HISTFILE##*/}]"
set -o | grep -E 'histexpand|history'
echo $HISTCMD
