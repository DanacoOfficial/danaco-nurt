// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bench/suites/scripts/sort.js
// Responsibility:   Sorting of numbers with a comparison function and of strings with the default order.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

var seed = 12345;

function next() {
  seed = (Math.imul(seed, 1103515245) + 12345) >>> 0;
  return seed;
}

var numbers = [];
for (var i = 0; i < 200000; i++) {
  numbers.push(next() % 1000000);
}
numbers.sort(function (a, b) {
  return a - b;
});

var numberHash = 0;
for (var j = 0; j < numbers.length; j++) {
  numberHash = (numberHash * 31 + numbers[j]) >>> 0;
}

var words = [];
for (var k = 0; k < 50000; k++) {
  words.push("w" + (next() % 100000).toString(36));
}
words.sort();

var wordHash = 0;
for (var m = 0; m < words.length; m++) {
  wordHash = (wordHash * 31 + words[m].length + words[m].charCodeAt(words[m].length - 1)) >>> 0;
}

console.log(
  "sort",
  numbers[0],
  numbers[numbers.length - 1],
  numberHash,
  words[0],
  words[words.length - 1],
  wordHash,
);

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
