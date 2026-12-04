function Add-Numbers($a, $b) { $a + $b }
Add-Numbers 2 3
Add-Numbers -b 10 -a 1
function Greet { param([string]$Name = 'world') "Hello, $Name" }
Greet
Greet -Name 'nurt'
