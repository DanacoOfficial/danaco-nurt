$a = [pscustomobject]@{ X = 1 }
$b = $a
$b.X = 5
$a.X
$c = $a.PSObject.Copy()
$c.X = 9
$a.X
$c.X
