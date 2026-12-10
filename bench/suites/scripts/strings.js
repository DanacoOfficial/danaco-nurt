// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bench/suites/scripts/strings.js
// Responsibility:   String operations: join, split, regular expression replace, search and character codes.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

var parts = [];
for (var i = 0; i < 100000; i++) {
  parts.push("segment-" + i + "-" + ((i * 7) % 1000));
}

var joined = parts.join(",");
var split = joined.split(",");
var swapped = joined.replace(/segment-(\d+)-(\d+)/g, function (match, first, second) {
  return second + ":" + first;
});

var hits = 0;
var position = 0;
while ((position = joined.indexOf("-99", position)) !== -1) {
  hits++;
  position += 3;
}

var built = "";
for (var j = 0; j < 50000; j++) {
  built += String.fromCharCode(97 + (j % 26));
}
// oxlint-disable-next-line unicorn/no-array-reverse -- the engines under test predate toReversed
var reversed = built.split("").reverse().join("");

var codeHash = 0;
for (var k = 0; k < reversed.length; k++) {
  codeHash = (codeHash * 33 + reversed.charCodeAt(k)) >>> 0;
}

console.log(
  "strings",
  joined.length,
  split.length,
  swapped.length,
  hits,
  reversed.charCodeAt(0),
  codeHash,
);

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
