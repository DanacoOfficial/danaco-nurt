bash -c 'echo "[$BASH_EXECUTION_STRING]"'
printf 'echo [${BASH_EXECUTION_STRING-unset}]\n' > s
bash s
