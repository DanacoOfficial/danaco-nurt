$words = 'apple', 'avocado', 'banana', 'blueberry', 'cherry'
$groups = $words | Group-Object { $_[0] }
foreach ($g in $groups) { '{0}:{1}' -f $g.Name, $g.Count }
