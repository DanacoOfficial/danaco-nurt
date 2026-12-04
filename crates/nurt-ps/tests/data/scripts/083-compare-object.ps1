$left = 'a', 'b', 'c'
$right = 'b', 'c', 'd'
Compare-Object $left $right | ForEach-Object { '{0}{1}' -f $_.InputObject, $_.SideIndicator }
