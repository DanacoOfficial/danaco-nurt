// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bench/suites/projects/build-model/src/text.ts
// Responsibility:   Tokenizer and formatter with literal types and template literal types for the model project.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

export type TokenKind = "word" | "number" | "space" | "symbol";

export type TokenName = `token:${TokenKind}`;

export interface Token {
  readonly kind: TokenKind;
  readonly text: string;
  readonly offset: number;
}

const patterns: ReadonlyArray<readonly [TokenKind, RegExp]> = [
  ["word", /^[A-Za-z_][A-Za-z0-9_]*/],
  ["number", /^[0-9]+/],
  ["space", /^\s+/],
  ["symbol", /^[^A-Za-z0-9_\s]/],
];

export function tokenize(input: string): Token[] {
  const tokens: Token[] = [];
  let offset = 0;
  while (offset < input.length) {
    const rest = input.slice(offset);
    let matched = false;
    for (const [kind, pattern] of patterns) {
      const found = pattern.exec(rest);
      if (found !== null) {
        tokens.push({ kind, text: found[0], offset });
        offset += found[0].length;
        matched = true;
        break;
      }
    }
    if (!matched) {
      offset += 1;
    }
  }
  return tokens;
}

export function nameOf(token: Token): TokenName {
  return `token:${token.kind}`;
}

export function countKinds(tokens: readonly Token[]): Record<TokenKind, number> {
  const counts: Record<TokenKind, number> = { word: 0, number: 0, space: 0, symbol: 0 };
  for (const token of tokens) {
    counts[token.kind] += 1;
  }
  return counts;
}

export function pad(value: string | number, width: number, side: "left" | "right" = "left"): string {
  const text = String(value);
  return side === "left" ? text.padStart(width) : text.padEnd(width);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
