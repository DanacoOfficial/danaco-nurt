$a, $b = 1, 2
"$a $b"
$a, $b = $b, $a
"$a $b"
$first, $rest = 1, 2, 3
$first
$rest -join ','
${weird name} = 'ok'
${weird name}
Set-Variable -Name dyn -Value 5
$dyn
(Get-Variable -Name dyn).Value
