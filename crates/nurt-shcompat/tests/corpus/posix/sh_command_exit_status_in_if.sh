if ls /nonexistent_xyz 2>/dev/null; then echo yes; else echo "no $?"; fi
if (exit 3); then :; else echo "sub $?"; fi
