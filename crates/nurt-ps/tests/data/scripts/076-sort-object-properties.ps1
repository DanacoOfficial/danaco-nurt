$people = @(
    [pscustomobject]@{ Name = 'Ann'; Age = 30 },
    [pscustomobject]@{ Name = 'Bob'; Age = 25 },
    [pscustomobject]@{ Name = 'Cid'; Age = 30 }
)
($people | Sort-Object Age, Name | ForEach-Object Name) -join ','
($people | Sort-Object Age -Descending | Select-Object -First 1).Name
