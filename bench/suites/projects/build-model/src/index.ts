// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bench/suites/projects/build-model/src/index.ts
// Responsibility:   Entry point of the model project: runs the other modules and returns a summary line.
// Dependencies:     model, store, matrix, text
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

import { Matrix, Rectangle, Square } from "./matrix";
import { Entity, groupBy, makeEntities, partition } from "./model";
import { Store } from "./store";
import { countKinds, tokenize } from "./text";

export function run(): string {
  const store = new Store<Entity>();
  let added = 0;
  store.subscribe((event) => {
    if (event.kind === "added") {
      added += 1;
    }
  });
  for (const entity of makeEntities(500)) {
    store.add(entity);
  }
  const everything = store.filter(() => true);
  const groups = groupBy(everything, (entity) => entity.tags[0] ?? "none");
  const [even, odd] = partition(everything, (entity) => entity.id % 2 === 0);
  const left = new Matrix(8, 8, (row, column) => row + column);
  const right = new Matrix(8, 8, (row, column) => row * column);
  const shapes = [new Rectangle(3, 4), new Square(5)].map((shape) => shape.area());
  const counts = countKinds(tokenize("let value = 42 + other_value;"));
  return [
    added,
    store.size,
    Object.keys(groups).length,
    even.length,
    odd.length,
    left.multiply(right).trace(),
    shapes.join("+"),
    counts.word,
  ].join(" ");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
