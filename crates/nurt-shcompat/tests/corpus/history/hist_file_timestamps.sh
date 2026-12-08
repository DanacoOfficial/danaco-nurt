HISTTIMEFORMAT='%Y '
echo a
history -w hf
grep -c '^#[0-9][0-9]*$' hf
