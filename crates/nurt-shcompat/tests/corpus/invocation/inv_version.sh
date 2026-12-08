bash --version | head -1
echo st=$?
bash --version >/dev/null; echo st=$?
bash -c 'echo $BASH_VERSION; echo "${BASH_VERSINFO[@]}"; echo ${BASH_VERSINFO[0]}'
