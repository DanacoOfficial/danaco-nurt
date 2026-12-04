'2024-03-05' -replace '(\d+)-(\d+)-(\d+)', '$3.$2.$1'
'John Smith' -replace '(?<f>\w+) (?<l>\w+)', '${l}, ${f}'
'aaa' -creplace 'A', 'b'
'aaa' -replace 'A', 'b'
