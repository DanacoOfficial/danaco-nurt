! true; echo $?
! false; echo $?
! echo x | grep -q y; echo $?
! { false; }; echo $?
if ! [ -f nonexistent ]; then echo notfound; fi
