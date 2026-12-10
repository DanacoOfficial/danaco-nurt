// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bench/suites/scripts/json.js
// Responsibility:   Serialization and parsing of a JSON document of 20000 records, ten rounds.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

var records = [];
for (var i = 0; i < 20000; i++) {
  records.push({
    id: i,
    name: "item-" + i,
    tags: ["a" + (i % 7), "b" + (i % 13)],
    nested: { x: i * 2, y: i % 5 === 0, z: null },
    text: "line " + i + " \"quoted\" \\ " + String.fromCharCode(233),
  });
}

var text = "";
var parsed = null;
var same = true;
for (var round = 0; round < 10; round++) {
  text = JSON.stringify(records);
  parsed = JSON.parse(text);
  same = same && JSON.stringify(parsed) === text;
}

console.log("json", text.length, parsed.length, same);

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
