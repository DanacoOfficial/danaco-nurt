// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bindings/node/src/response-model.ts
// Responsibility:   Holds the Response class, apart from the conversion, so that errors.ts imports it without a cycle.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

import type { Report, ReportError, ResponseEnvelope } from "./types.js";

/** Response to a request: the effect report and, for text formats, the rendered text. */
export class Response {
  /** Response envelope `nurt-response/1` as received. */
  readonly raw: ResponseEnvelope;

  // Creates the model of the response from the raw envelope.
  constructor(raw: ResponseEnvelope) {
    this.raw = raw;
  }

  /** Effect report `nurt-report/1`. */
  get report(): Report {
    return this.raw.report;
  }

  /**
   * Reports of the pipelines of a script that ran several operations, in
   * program order; empty for a program with a single operation. They are not
   * paged and carry no `next_cursor`.
   */
  get reports(): readonly Report[] {
    return this.raw.reports ?? [];
  }

  /** Rendered text, present for the formats `text`, `markdown` and `compact`. */
  get text(): string | undefined {
    return this.raw.rendered?.text;
  }

  /** Whether the report carries no language error. */
  get ok(): boolean {
    return this.raw.report.error === undefined;
  }

  /** Language error of the report, when present. */
  get error(): ReportError | undefined {
    return this.raw.report.error;
  }

  /** Cursor of the next page, absent on the last page. */
  get nextCursor(): string | undefined {
    return this.raw.report.next_cursor;
  }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
