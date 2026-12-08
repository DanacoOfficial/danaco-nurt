[[ 5 -gt 3 ]] && echo gt
[[ 5 -le 5 ]] && echo le
[[ 010 -eq 8 ]] && echo octal_arith
touch f; mkdir d
[[ -f f && -d d && -e f && ! -e nofile ]] && echo files
[[ -s f ]] || echo empty_file
echo x > g
[[ -s g ]] && echo nonempty_file
[[ f -nt g ]] || echo not_newer
[[ -r f && -w f ]] && echo rw
[[ -L f ]] || echo not_link
ln -s f lnk
[[ -L lnk && -h lnk ]] && echo link
