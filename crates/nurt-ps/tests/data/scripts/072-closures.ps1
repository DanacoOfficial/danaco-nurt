$counter = 0
$inc = { $script:counter++ }
& $inc
& $inc
$counter
$mult = 3
$f = { param($v) $v * $mult }.GetNewClosure()
$mult = 100
& $f 2
