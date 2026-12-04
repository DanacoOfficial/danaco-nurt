$list = [System.Collections.Generic.List[int]]::new()
$list.Add(3)
$list.Add(1)
$list.Add(2)
$list.Sort()
$list -join ','
$list.Contains(2)
$list.Count
