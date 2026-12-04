$items = @(
    [pscustomobject]@{ Name = 'a'; Value = 3 },
    [pscustomobject]@{ Name = 'b'; Value = 1 },
    [pscustomobject]@{ Name = 'c'; Value = 2 }
)
($items | Sort-Object Value | Select-Object -ExpandProperty Name) -join ','
($items | Select-Object -First 2 | ForEach-Object Name) -join ','
($items | Select-Object -Last 1).Name
