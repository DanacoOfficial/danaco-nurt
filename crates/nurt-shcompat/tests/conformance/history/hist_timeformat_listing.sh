echo a
HISTTIMEFORMAT='[%Y] '
history 2 | sed 's/[0-9][0-9][0-9][0-9]\]/YEAR]/'
