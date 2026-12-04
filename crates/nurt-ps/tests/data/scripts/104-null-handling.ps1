$n = $null
$n -eq $null
[string]::IsNullOrEmpty($n)
$n ?? 'default'
$n.Length
@($n).Count
$a = $null; $a ??= 'set'; $a
