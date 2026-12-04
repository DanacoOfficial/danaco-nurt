$o = [pscustomobject]@{ Name = 'disk'; Size = 100 }
$o.Name
$o.Size * 2
$o.PSObject.Properties.Name -join ','
