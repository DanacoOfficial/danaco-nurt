$h = [ordered]@{ one = 1; two = 2; three = 3 }
foreach ($key in $h.Keys) { "$key=$($h[$key])" }
$h.Values -join ','
