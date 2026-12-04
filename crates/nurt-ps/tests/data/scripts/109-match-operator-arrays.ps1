$lines = 'error: one', 'ok', 'error: two'
($lines -match '^error') -join ';'
($lines -notmatch '^error') -join ';'
'abc' -match 'z'
$matches -eq $null
