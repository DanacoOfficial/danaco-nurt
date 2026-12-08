command true; echo $?; command false; echo $?; command -v true >/dev/null; echo $?; command -v nonexistent_xyz; echo $?
