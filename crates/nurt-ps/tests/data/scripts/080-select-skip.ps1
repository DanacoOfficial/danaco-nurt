(1..10 | Select-Object -Skip 7) -join ','
(1..10 | Select-Object -First 3 -Skip 2) -join ','
(1..10 | Select-Object -Last 2) -join ','
