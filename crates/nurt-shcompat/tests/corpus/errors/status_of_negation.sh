! true
echo "rc=$?"
! false
echo "rc=$?"
! nonexistent_command_xyz 2>/dev/null
echo "rc=$?"
