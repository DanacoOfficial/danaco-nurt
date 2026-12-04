function Fact([int]$n) { if ($n -le 1) { 1 } else { $n * (Fact ($n - 1)) } }
Fact 5
Fact 10
function Fib([int]$n) { if ($n -lt 2) { $n } else { (Fib ($n - 1)) + (Fib ($n - 2)) } }
(0..10 | ForEach-Object { Fib $_ }) -join ','
