switch -Wildcard ('report.txt') {
    '*.csv' { 'csv' }
    '*.txt' { 'text' }
}
switch -Regex ('abc123') {
    '^\d+$' { 'digits' }
    '\d' { 'has digit' }
    '^a' { 'starts with a' }
}
