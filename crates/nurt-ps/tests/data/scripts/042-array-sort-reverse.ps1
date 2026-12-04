$a = 3, 1, 2
$s = $a | Sort-Object
$s -join ','
$d = $a | Sort-Object -Descending
$d -join ','
[array]::Reverse($a)
$a -join ','
