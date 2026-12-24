// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bindings/node/scripts/prepare-pack.mjs
// Responsibility:   Source file bindings/node/scripts/prepare-pack.mjs.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.14, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

// Copies LICENSE and NOTICE into the main package and into every platform package
// under npm/, so that each packed tarball carries the texts that apply to it.

import { copyFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const NAMES = ["LICENSE", "NOTICE"];

const packageDirectory = join(dirname(fileURLToPath(import.meta.url)), "..");
const repositoryDirectory = join(packageDirectory, "..", "..");
const platformDirectory = join(packageDirectory, "npm");

// The main package holds the JavaScript library (Apache-2.0); a platform package
// holds the program (Danaco Nurt License).
const targets = [
  { directory: packageDirectory, source: join(packageDirectory, "legal") },
  ...readdirSync(platformDirectory, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => ({ directory: join(platformDirectory, entry.name), source: repositoryDirectory })),
];

for (const { directory, source } of targets) {
  for (const name of NAMES) {
    copyFileSync(join(source, name), join(directory, name));
  }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
