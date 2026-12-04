$o = [pscustomobject]@{ A = 1 }
$o | Add-Member -NotePropertyName B -NotePropertyValue 2
$o.B
$o | Add-Member -MemberType ScriptMethod -Name Sum -Value { $this.A + $this.B }
$o.Sum()
