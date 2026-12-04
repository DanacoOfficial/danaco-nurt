$a = 1, 2, 2, 3, 3, 3
($a | Select-Object -Unique) -join ','
($a | Sort-Object -Unique) -join ','
@($a | Where-Object { $_ -eq 3 }).Count
