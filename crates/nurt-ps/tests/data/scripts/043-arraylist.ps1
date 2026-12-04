$list = [System.Collections.ArrayList]::new()
[void]$list.Add('a')
[void]$list.Add('b')
$list.Count
$list.Insert(0, 'z')
$list -join ','
$list.Remove('a')
$list -join ','
