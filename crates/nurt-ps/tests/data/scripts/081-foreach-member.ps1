$items = 'alpha', 'beta'
($items | ForEach-Object Length) -join ','
($items | ForEach-Object ToUpper) -join ','
($items.Length) -join ','
