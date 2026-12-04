$result = Get-Item -Path '/nonexistent/nurt/path' -ErrorAction SilentlyContinue
$result -eq $null
$?
Get-Item -Path '/nonexistent/nurt/path' -ErrorAction SilentlyContinue -ErrorVariable problem
$problem.Count
