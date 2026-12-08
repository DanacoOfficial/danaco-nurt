printf '%d %i %u\n' 10 -10 10
printf '%x %X %o %b\n' 255 255 8 '\x41\n'
printf '%e %f %g\n' 1.5 1.5 1.5
printf '%5.2f|%-8.3f|%08.2f\n' 3.14159 2.5 -1.5
printf '%.3s|%10s|%-10s|\n' abcdef abc abc
printf '%+d % d\n' 5 5
printf '%#x %#o\n' 255 8
printf '%d\n' 0x1f 010 "'a" 
printf '%s\n' "$(printf '%d' 3000000000)"
