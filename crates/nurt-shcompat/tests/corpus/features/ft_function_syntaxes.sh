function f1 { echo f1; }
function f2() { echo f2; }
f3() ( echo f3-subshell )
f4() if true; then echo f4; fi
f-5() { echo dash; }
f1; f2; f3; f4; f-5
declare -F | sort
