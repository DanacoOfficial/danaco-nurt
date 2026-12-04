$h = @{}
$h.a = 1
$h['b'] = 2
$h.Add('c', 3)
$h.Count
$h.Remove('b')
$h.Count
($h.Keys | Sort-Object) -join ','
