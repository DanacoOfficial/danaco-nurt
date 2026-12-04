$n = 1..10
($n | Where-Object { $_ % 3 -eq 0 }) -join ','
($n | Where-Object { $_ -gt 8 }) -join ','
$words = 'apple', 'kiwi', 'banana'
($words | Where-Object Length -gt 4) -join ','
