echo 'echo [$-]' | bash
echo 'echo [$-]' | bash -s
echo 'echo [$-]; echo $PS1' | bash -i 2>/dev/null
