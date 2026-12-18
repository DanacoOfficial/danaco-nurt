// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bench/suites/scripts/esm-import.mjs
// Responsibility:   ES module that imports core modules, to measure the start of the ES module loader.
// Dependencies:     node:fs, node:path, node:os
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

import fs from "node:fs";
import os from "node:os";
import path from "node:path";

console.log(typeof fs.readFileSync, typeof os.platform, path.sep.length);

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
