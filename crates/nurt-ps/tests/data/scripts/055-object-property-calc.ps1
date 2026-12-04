$items = @(
    [pscustomobject]@{ Name = 'x'; Price = 2.5; Qty = 4 },
    [pscustomobject]@{ Name = 'y'; Price = 1; Qty = 3 }
)
$items | Select-Object Name, @{ Name = 'Total'; Expression = { $_.Price * $_.Qty } } | ForEach-Object { '{0}={1}' -f $_.Name, $_.Total }
