1..3 | ForEach-Object { $_ * 10 } | ForEach-Object { "v$_" }
$result = 'b', 'a' | Sort-Object
$result[0]
