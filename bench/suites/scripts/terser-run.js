// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bench/suites/scripts/terser-run.js
// Responsibility:   Final part of the terser scenario: compresses and mangles the text in SOURCE with the library terser.
// Dependencies:     terser (defines the global Terser), SOURCE (defined by the part that precedes this one)
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

var minified = Terser.minify_sync(SOURCE);

console.log("terser", SOURCE.length, minified.code.length);

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
