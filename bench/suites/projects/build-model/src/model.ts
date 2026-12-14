// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bench/suites/projects/build-model/src/model.ts
// Responsibility:   Types and generic helpers of the model project that the TypeScript compiler checks in the build scenario.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

export interface Entity {
  readonly id: number;
  readonly name: string;
  readonly tags: readonly string[];
}

export type Predicate<T> = (value: T) => boolean;

export type Mapper<T, R> = (value: T, index: number) => R;

export type Grouped<T> = { [key: string]: T[] };

export type DeepReadonly<T> = T extends (infer U)[]
  ? readonly DeepReadonly<U>[]
  : T extends object
    ? { readonly [K in keyof T]: DeepReadonly<T[K]> }
    : T;

export type Result<T, E = Error> = { ok: true; value: T } | { ok: false; error: E };

export function success<T>(value: T): Result<T> {
  return { ok: true, value };
}

export function failure<T>(message: string): Result<T> {
  return { ok: false, error: new Error(message) };
}

export function groupBy<T>(items: readonly T[], key: Mapper<T, string>): Grouped<T> {
  const groups: Grouped<T> = {};
  items.forEach((item, index) => {
    const name = key(item, index);
    const bucket = groups[name] ?? (groups[name] = []);
    bucket.push(item);
  });
  return groups;
}

export function partition<T>(items: readonly T[], test: Predicate<T>): [T[], T[]] {
  const accepted: T[] = [];
  const rejected: T[] = [];
  for (const item of items) {
    (test(item) ? accepted : rejected).push(item);
  }
  return [accepted, rejected];
}

export function makeEntities(count: number): Entity[] {
  const entities: Entity[] = [];
  for (let id = 0; id < count; id++) {
    entities.push({ id, name: `entity-${id}`, tags: [`group-${id % 7}`, `kind-${id % 3}`] });
  }
  return entities;
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
