echo {a,b}{c,d}{e,f} | wc -w | tr -d ' '
echo {1..3}{a,b}
echo a{,b}c
echo {a..c}{1..2}
echo {1..-3}
echo {a}b {a,}b
echo \{a,b\} "{a,b}"
n=3; echo {1..$n}
echo {001..003} {-2..2}
echo {a..e..2} {10..1..3}
