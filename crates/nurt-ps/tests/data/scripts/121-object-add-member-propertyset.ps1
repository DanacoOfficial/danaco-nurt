$o = [pscustomobject]@{ A = 1; B = 2; C = 3 }
$o | Add-Member -MemberType PropertySet -Name Pair -Value @('A', 'B')
$o | Get-Member -MemberType PropertySet | ForEach-Object { $_.Name }
