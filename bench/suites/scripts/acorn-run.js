// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bench/suites/scripts/acorn-run.js
// Responsibility:   Final part of the acorn scenario: parses the text in SOURCE with the library acorn.
// Dependencies:     acorn (defines the global acorn), SOURCE (defined by the part that precedes this one)
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

var tree = acorn.parse(SOURCE, { ecmaVersion: "latest", sourceType: "script" });

console.log("acorn", SOURCE.length, tree.body.length, tree.end);

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
