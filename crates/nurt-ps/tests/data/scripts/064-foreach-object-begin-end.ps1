1..4 | ForEach-Object -Begin { $total = 0 } -Process { $total += $_ } -End { "total=$total" }
