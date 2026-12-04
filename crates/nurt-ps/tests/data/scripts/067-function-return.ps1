function Get-Square([int]$x) { return $x * $x }
Get-Square 7
function Get-Many { 1; 2; return 3 }
(Get-Many) -join ','
function Get-Nothing { return }
(Get-Nothing) -eq $null
