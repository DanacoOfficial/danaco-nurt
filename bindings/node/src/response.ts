// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bindings/node/src/response.ts
// Responsibility:   Converts a result received from the server into a Response and exports the class.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

import { NurtError } from "./errors.js";
import { isObject } from "./json.js";
import { Response } from "./response-model.js";
import type { ResponseEnvelope } from "./types.js";

export { Response };

/**
 * Converts a result received from the server into a {@link Response}.
 *
 * @throws {NurtError} `NURT_E_INTERNAL` when the result has no report.
 */
export function toResponse(value: unknown): Response {
  if (!isObject(value) || !isObject(value["report"])) {
    throw new NurtError("NURT_E_INTERNAL", "the server returned a result without a report");
  }
  return new Response(value as unknown as ResponseEnvelope);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
