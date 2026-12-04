$x = 1..3 | Tee-Object -Variable copy | ForEach-Object { $_ + 1 }
$x -join ','
$copy -join ','
1..5 | Out-Null
'after'
