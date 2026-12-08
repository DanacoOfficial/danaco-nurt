HOME=/home/u
echo ~ ~/ ~/x "~" '~' ~root/y | sed 's#/root#ROOT#'
x=~; echo $x
y=a:~:b; echo $y
echo a=~ 
echo ~+/q ~-/q
