printf 'echo custom-rc\n' > myrc
bash -i --rcfile myrc -c 'echo main' < /dev/null 2>/dev/null
bash -i --init-file myrc -c 'echo main' < /dev/null 2>/dev/null
bash --rcfile myrc -c 'echo main' < /dev/null
bash -i --rcfile nosuchrc -c 'echo main' < /dev/null 2>&1
