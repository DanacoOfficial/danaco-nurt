$d = [datetime]::new(2024, 2, 28, 13, 45, 0)
$d.AddDays(2).ToString('yyyy-MM-dd')
$d.DayOfWeek
$d.ToString('HH:mm')
($d.AddHours(12) - $d).TotalHours
[datetime]::IsLeapYear(2024)
$span = [timespan]::FromMinutes(90)
$span.Hours
$span.TotalMinutes
