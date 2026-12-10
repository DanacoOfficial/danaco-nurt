// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/performance.rs
// Responsibility:   The internalBinding('performance') binding: the clock, the milestones, the observer counters and the histograms.
// Dependencies:     nurt_js, crate::bindings::process_methods, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `performance` binding.
//!
//! What `lib/internal/perf/*` and `lib/internal/histogram.js` read from
//! `src/node_perf.cc` and `src/histogram.cc`:
//!
//! * `now()`: the milliseconds since the start of the process, as a fraction;
//! * `getTimeOrigin()` and `getTimeOriginTimestamp()`: the origin of the clock
//!   (zero) and the wall-clock time of the start of the process in milliseconds
//!   since the epoch;
//! * `milestones`: a `Float64Array` of eight entries in nanoseconds
//!   (`NODE_PERFORMANCE_MILESTONE_*`); `markBootstrapComplete()` stores the time
//!   of the end of the bootstrap;
//! * `observerCounts`: a `Uint32Array` with one counter per entry type;
//! * `constants`: the numbers of the entry types, the milestones and the
//!   garbage collection kinds and flags;
//! * `setupObservers`, `installGarbageCollectionTracking`,
//!   `removeGarbageCollectionTracking`, `notify` and `loopIdleTime`: the engine
//!   reports no garbage collection events, so they store nothing and
//!   `loopIdleTime()` is zero;
//! * `Histogram`, `SlidingWindowHistogram` and `createELDHistogram`: the
//!   histogram handles, written in JavaScript (see [`HISTOGRAM_SOURCE`]).
//!
//! # Histograms
//!
//! A `Histogram` handle is a High Dynamic Range histogram with the bucket
//! layout of the HdrHistogram library that Node uses: values are counted in
//! buckets whose width doubles with the magnitude, so that the relative error
//! stays below the number of significant `figures`. The handle implements
//! `record`, `recordDelta`, `recordCorrected`, `add`, `subtract`, `reset`,
//! `snapshot` and `diff`, and the readers `count`, `min`, `max`, `mean`,
//! `stddev`, `exceeds`, `percentile` and `percentiles` with their `BigInt`
//! forms. Values above 2^53 are held as double-precision numbers. With a
//! `halfLife` (in milliseconds) the handle keeps the exponentially weighted
//! mean, deviation and error rate that `ewmaMean()`, `ewmaStddev()` and
//! `ewmaErrorRate()` read: a value recorded `dt` milliseconds after the previous
//! one weighs `1 - 2^(-dt / halfLife)`, and it counts as an error when it is
//! above a non-zero `threshold`. `export()` returns the state as a CBOR map in a
//! `Uint8Array` (the version, the bounds, the figures, the pairs of bucket index
//! and count, the counters, the extreme values and the state of the weighted
//! statistics) and `Histogram.import(data)` rebuilds a handle from it, or throws
//! `ERR_INVALID_ARG_VALUE` for data that is not such a map. The readers that
//! need statistics beyond these (the confidence intervals, the tests of two
//! histograms, `qrde`, the buckets and the moments) throw
//! `ERR_METHOD_NOT_IMPLEMENTED`. Cloning a
//! histogram with `structuredClone` or `postMessage` needs the clone hooks of
//! `lib/internal/worker/js_transferable.js` in the `messaging` binding, which
//! it does not honour yet, so such a clone throws `DataCloneError`.
//!
//! `createELDHistogram(resolution, samplePerIteration, lowest, highest,
//! figures)` returns a handle with `start()` and `stop()`. `start()` arms an
//! interval timer of `resolution` milliseconds that is unreferenced, so it does
//! not keep the process alive; every tick records the nanoseconds since the
//! previous tick, which is the resolution plus the delay of the event loop.
//! With `samplePerIteration` the handle arms an unreferenced immediate instead
//! and re-arms it in its own callback, so that one sample is recorded in the
//! check phase of every iteration of the loop: the nanoseconds since the
//! previous iteration.

use std::time::{SystemTime, UNIX_EPOCH};

use nurt_js::{
    CallInfo, JsResult, Persistent, Scope, ScopeExt, ScriptOptions, TypedArrayKind, Value,
};

use crate::bindings::process_methods::process_uptime_seconds;
use crate::environment::Environment;
use crate::errors;

const MILESTONE_COUNT: usize = 8;
const ENTRY_TYPE_COUNT: usize = 5;
const MILESTONE_BOOTSTRAP_COMPLETE: usize = 7;

const STATE_KEY: &str = "nurt.node.performance";

struct PerformanceState {
    milestones: Persistent,
}

/// The histogram handles. It is the body of a function with the parameter
/// `host` (an object with `now()`, the milliseconds since the start of the
/// process, and `notImplemented(name)`, which throws) that returns the
/// members of the binding.
pub const HISTOGRAM_SOURCE: &str = r##"
'use strict';
const INT64_MAX = 9223372036854775807;
const INT64_MAX_BIG = 9223372036854775807n;
const nowNs = () => Math.round(host.now() * 1e6);
const toNumber = (value) => (typeof value === 'bigint' ? Number(value) : value);
const toBig = (value) => (value >= INT64_MAX ? INT64_MAX_BIG : BigInt(Math.trunc(value)));

const STATE_KEYS = [
  'version', 'lowest', 'highest', 'figures', 'halfLife', 'threshold', 'exceeds', 'min', 'max',
  'ewmaCount', 'ewmaMean', 'ewmaVariance', 'ewmaErrors', 'counts',
];

const invalidData = (reason) => {
  const error = new TypeError(`The argument 'data' ${reason}.`);
  error.code = 'ERR_INVALID_ARG_VALUE';
  return error;
};

const cborHead = (out, major, value) => {
  const lead = major << 5;
  if (value < 24) {
    out.push(lead | value);
  } else if (value < 0x100) {
    out.push(lead | 24, value);
  } else if (value < 0x10000) {
    out.push(lead | 25, value >> 8, value & 0xff);
  } else if (value < 0x100000000) {
    out.push(lead | 26, value >>> 24, (value >>> 16) & 0xff, (value >>> 8) & 0xff, value & 0xff);
  } else {
    const high = Math.floor(value / 0x100000000);
    const low = value >>> 0;
    out.push(lead | 27, high >>> 24, (high >>> 16) & 0xff, (high >>> 8) & 0xff, high & 0xff,
      low >>> 24, (low >>> 16) & 0xff, (low >>> 8) & 0xff, low & 0xff);
  }
};

const cborNumber = (out, value) => {
  if (Number.isInteger(value) && value >= 0 && value <= Number.MAX_SAFE_INTEGER) {
    cborHead(out, 0, value);
    return;
  }
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, value);
  out.push(0xfb);
  for (let at = 0; at < 8; at++) out.push(view.getUint8(at));
};

const cborText = (out, text) => {
  cborHead(out, 3, text.length);
  for (let at = 0; at < text.length; at++) out.push(text.charCodeAt(at));
};

const encodeState = (state) => {
  const out = [];
  cborHead(out, 5, STATE_KEYS.length);
  for (const key of STATE_KEYS) {
    cborText(out, key);
    if (key === 'counts') {
      cborHead(out, 4, state.counts.length);
      for (const item of state.counts) cborNumber(out, item);
    } else {
      cborNumber(out, state[key]);
    }
  }
  return new Uint8Array(out);
};

const decodeState = (data) => {
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
  let at = 0;
  const take = (size) => {
    if (at + size > view.byteLength) throw invalidData('ends inside a CBOR item');
    at += size;
    return at - size;
  };
  const head = () => {
    const lead = view.getUint8(take(1));
    const major = lead >> 5;
    const extra = lead & 0x1f;
    if (major === 7 && extra === 27) return { major, value: view.getFloat64(take(8)), float: true };
    if (extra < 24) return { major, value: extra };
    if (extra === 24) return { major, value: view.getUint8(take(1)) };
    if (extra === 25) return { major, value: view.getUint16(take(2)) };
    if (extra === 26) return { major, value: view.getUint32(take(4)) };
    if (extra === 27) {
      const high = view.getUint32(take(4));
      return { major, value: high * 0x100000000 + view.getUint32(take(4)) };
    }
    throw invalidData('holds an unsupported CBOR item');
  };
  const number = () => {
    const item = head();
    if (item.major !== 0 && item.float !== true) throw invalidData('holds a value that is not a number');
    return item.value;
  };
  const root = head();
  if (root.major !== 5 || root.value !== STATE_KEYS.length) {
    throw invalidData('is not an exported histogram');
  }
  const state = {};
  for (const key of STATE_KEYS) {
    const name = head();
    if (name.major !== 3) throw invalidData('is not an exported histogram');
    let text = '';
    for (let index = 0; index < name.value; index++) text += String.fromCharCode(view.getUint8(take(1)));
    if (text !== key) throw invalidData('is not an exported histogram');
    if (key === 'counts') {
      const list = head();
      if (list.major !== 4 || list.value % 2 !== 0) throw invalidData('holds bucket counts that are not pairs');
      state.counts = [];
      for (let index = 0; index < list.value; index++) state.counts.push(number());
    } else {
      state[key] = number();
    }
  }
  if (at !== view.byteLength) throw invalidData('has bytes after the histogram');
  if (state.version !== 1) throw invalidData('is of an unknown version of the export');
  if (!(state.lowest >= 1) || !(state.highest >= 2 * state.lowest) ||
      !Number.isInteger(state.figures) || state.figures < 1 || state.figures > 5) {
    throw invalidData('holds bounds that no histogram has');
  }
  return state;
};

class Histogram {
  #lowest;
  #highest;
  #figures;
  #unit;
  #halfMagnitude;
  #subCount;
  #half;
  #countsLength;
  #counts = new Map();
  #total = 0;
  #minValue = INT64_MAX;
  #maxValue = 0;
  #exceeds = 0;
  #resets = 0;
  #previous = 0;
  #halfLife = 0;
  #threshold = 0;
  #ewmaCount = 0;
  #ewmaTime = 0;
  #ewmaMean = 0;
  #ewmaVariance = 0;
  #ewmaErrors = 0;

  constructor(lowest, highest, figures, halfLife, threshold) {
    this.#halfLife = halfLife > 0 ? halfLife : 0;
    this.#threshold = threshold > 0 ? threshold : 0;
    this.#lowest = Math.max(1, toNumber(lowest));
    this.#highest = toNumber(highest);
    this.#figures = figures;
    const largest = 2 * 10 ** figures;
    const subCountMagnitude = Math.ceil(Math.log2(largest));
    this.#halfMagnitude = Math.max(subCountMagnitude, 1) - 1;
    this.#unit = Math.floor(Math.log2(this.#lowest));
    this.#subCount = 2 ** (this.#halfMagnitude + 1);
    this.#half = this.#subCount / 2;
    let untrackable = this.#subCount * 2 ** this.#unit;
    let buckets = 1;
    while (untrackable <= this.#highest) {
      if (untrackable > INT64_MAX / 2) {
        buckets++;
        break;
      }
      untrackable *= 2;
      buckets++;
    }
    this.#countsLength = (buckets + 1) * this.#half;
  }

  static import(data) {
    const state = decodeState(data);
    const histogram = new Histogram(
      state.lowest, state.highest, state.figures, state.halfLife, state.threshold);
    histogram.#restore(state);
    return histogram;
  }

  #restore(state) {
    for (let at = 0; at < state.counts.length; at += 2) {
      const index = state.counts[at];
      if (index >= this.#countsLength) throw invalidData('holds a bucket outside the histogram');
      this.#counts.set(index, state.counts[at + 1]);
    }
    this.#refresh();
    this.#exceeds = state.exceeds;
    this.#minValue = state.min;
    this.#maxValue = state.max;
    this.#ewmaCount = state.ewmaCount;
    this.#ewmaMean = state.ewmaMean;
    this.#ewmaVariance = state.ewmaVariance;
    this.#ewmaErrors = state.ewmaErrors;
    this.#ewmaTime = host.now();
  }

  export() {
    const counts = [];
    for (const [index, count] of this.#sorted()) counts.push(index, count);
    return encodeState({
      version: 1,
      lowest: this.#lowest,
      highest: this.#highest,
      figures: this.#figures,
      halfLife: this.#halfLife,
      threshold: this.#threshold,
      exceeds: this.#exceeds,
      min: this.#minValue,
      max: this.#maxValue,
      ewmaCount: this.#ewmaCount,
      ewmaMean: this.#ewmaMean,
      ewmaVariance: this.#ewmaVariance,
      ewmaErrors: this.#ewmaErrors,
      counts,
    });
  }

  #observe(value) {
    if (this.#halfLife === 0) return;
    const time = host.now();
    const error = this.#threshold > 0 && value > this.#threshold ? 1 : 0;
    if (this.#ewmaCount === 0) {
      this.#ewmaMean = value;
      this.#ewmaVariance = 0;
      this.#ewmaErrors = error;
    } else {
      const weight = 1 - 2 ** (-(time - this.#ewmaTime) / this.#halfLife);
      const difference = value - this.#ewmaMean;
      const step = weight * difference;
      this.#ewmaMean += step;
      this.#ewmaVariance = (1 - weight) * (this.#ewmaVariance + difference * step);
      this.#ewmaErrors += weight * (error - this.#ewmaErrors);
    }
    this.#ewmaTime = time;
    this.#ewmaCount++;
  }

  ewmaMean() {
    return this.#halfLife === 0 ? 0 : this.#ewmaMean;
  }

  ewmaStddev() {
    return this.#halfLife === 0 ? 0 : Math.sqrt(this.#ewmaVariance);
  }

  ewmaErrorRate() {
    return this.#halfLife === 0 || this.#threshold === 0 ? 0 : this.#ewmaErrors;
  }

  #bucketOf(value) {
    let bucket = 0;
    let limit = this.#subCount * 2 ** this.#unit;
    while (value >= limit) {
      limit *= 2;
      bucket++;
    }
    return bucket;
  }

  #indexOf(value) {
    const bucket = this.#bucketOf(value);
    const sub = Math.floor(value / 2 ** (bucket + this.#unit));
    return (bucket + 1) * this.#half + (sub - this.#half);
  }

  #valueAt(index) {
    let bucket = Math.floor(index / this.#half) - 1;
    let sub = (index % this.#half) + this.#half;
    if (bucket < 0) {
      sub -= this.#half;
      bucket = 0;
    }
    return sub * 2 ** (bucket + this.#unit);
  }

  #rangeSize(value) {
    return 2 ** (this.#unit + this.#bucketOf(value));
  }

  #lowestEquivalent(value) {
    const bucket = this.#bucketOf(value);
    const width = 2 ** (bucket + this.#unit);
    return Math.floor(value / width) * width;
  }

  #highestEquivalent(value) {
    return this.#lowestEquivalent(value) + this.#rangeSize(value) - 1;
  }

  #medianEquivalent(value) {
    return this.#lowestEquivalent(value) + Math.floor(this.#rangeSize(value) / 2);
  }

  #sorted() {
    return [...this.#counts].sort((a, b) => a[0] - b[0]);
  }

  #add(value, count) {
    if (value < 0 || value > this.#highest) return false;
    const index = this.#indexOf(value);
    if (index >= this.#countsLength) return false;
    this.#counts.set(index, (this.#counts.get(index) ?? 0) + count);
    this.#total += count;
    if (value < this.#minValue && value !== 0) this.#minValue = value;
    if (value > this.#maxValue) this.#maxValue = value;
    return true;
  }

  record(value) {
    value = toNumber(value);
    if (this.#add(value, 1)) this.#observe(value);
    else this.#exceeds++;
  }

  recordCorrected(value, expectedInterval) {
    value = toNumber(value);
    expectedInterval = toNumber(expectedInterval);
    this.record(value);
    if (expectedInterval > 0 && value > expectedInterval) {
      let missing = value - expectedInterval;
      while (missing >= expectedInterval) {
        this.record(missing);
        missing -= expectedInterval;
      }
    }
  }

  recordDelta() {
    const time = nowNs();
    const previous = this.#previous;
    this.#previous = time;
    if (previous > 0) this.record(time - previous);
  }

  #refresh() {
    this.#total = 0;
    this.#minValue = INT64_MAX;
    this.#maxValue = 0;
    for (const [index, count] of this.#counts) {
      this.#total += count;
      const value = this.#valueAt(index);
      if (value < this.#minValue && value !== 0) this.#minValue = value;
      if (value > this.#maxValue) this.#maxValue = value;
    }
  }

  add(other) {
    for (const [index, count] of other.#counts) {
      this.#counts.set(index, (this.#counts.get(index) ?? 0) + count);
    }
    this.#exceeds += other.#exceeds;
    const minValue = this.#minValue;
    const maxValue = this.#maxValue;
    this.#refresh();
    this.#minValue = Math.min(this.#minValue, minValue);
    this.#maxValue = Math.max(this.#maxValue, maxValue);
  }

  subtract(other) {
    for (const [index, count] of other.#counts) {
      const rest = (this.#counts.get(index) ?? 0) - count;
      if (rest > 0) this.#counts.set(index, rest);
      else this.#counts.delete(index);
    }
    this.#refresh();
    this.#resets++;
  }

  reset() {
    this.#counts.clear();
    this.#total = 0;
    this.#minValue = INT64_MAX;
    this.#maxValue = 0;
    this.#exceeds = 0;
    this.#previous = 0;
    this.#ewmaCount = 0;
    this.#ewmaMean = 0;
    this.#ewmaVariance = 0;
    this.#ewmaErrors = 0;
    this.#resets++;
  }

  resetCount() {
    return this.#resets;
  }

  snapshot() {
    const copy = new Histogram(
      this.#lowest, this.#highest, this.#figures, this.#halfLife, this.#threshold);
    copy.#counts = new Map(this.#counts);
    copy.#total = this.#total;
    copy.#minValue = this.#minValue;
    copy.#maxValue = this.#maxValue;
    copy.#exceeds = this.#exceeds;
    copy.#ewmaCount = this.#ewmaCount;
    copy.#ewmaTime = this.#ewmaTime;
    copy.#ewmaMean = this.#ewmaMean;
    copy.#ewmaVariance = this.#ewmaVariance;
    copy.#ewmaErrors = this.#ewmaErrors;
    return copy;
  }

  diff(other) {
    const copy = this.snapshot();
    copy.subtract(other);
    copy.#resets = 0;
    return copy;
  }

  count() {
    return this.#total;
  }

  countBigInt() {
    return BigInt(this.#total);
  }

  min() {
    if (this.#counts.get(0) > 0) return 0;
    if (this.#minValue === INT64_MAX) return INT64_MAX;
    return this.#lowestEquivalent(this.#minValue);
  }

  minBigInt() {
    return toBig(this.min());
  }

  max() {
    return this.#maxValue === 0 ? 0 : this.#highestEquivalent(this.#maxValue);
  }

  maxBigInt() {
    return toBig(this.max());
  }

  exceeds() {
    return this.#exceeds;
  }

  exceedsBigInt() {
    return BigInt(this.#exceeds);
  }

  mean() {
    let sum = 0;
    for (const [index, count] of this.#sorted()) {
      sum += count * this.#medianEquivalent(this.#valueAt(index));
    }
    return sum / this.#total;
  }

  stddev() {
    if (this.#total === 0) return NaN;
    const mean = this.mean();
    let sum = 0;
    for (const [index, count] of this.#sorted()) {
      const deviation = this.#medianEquivalent(this.#valueAt(index)) - mean;
      sum += deviation * deviation * count;
    }
    return Math.sqrt(sum / this.#total);
  }

  percentile(percentile) {
    const requested = Math.min(percentile, 100);
    const target = Math.max(Math.trunc((requested / 100) * this.#total + 0.5), 1);
    let cumulative = 0;
    for (const [index, count] of this.#sorted()) {
      cumulative += count;
      if (cumulative >= target) return this.#highestEquivalent(this.#valueAt(index));
    }
    return this.#highestEquivalent(0);
  }

  percentileBigInt(percentile) {
    return toBig(this.percentile(percentile));
  }

  #eachPercentile(visit) {
    const entries = this.#sorted();
    let position = -1;
    let cumulative = 0;
    let value = 0;
    let next = 0;
    let seenLast = false;
    for (;;) {
      if (cumulative >= this.#total) {
        if (seenLast) return;
        seenLast = true;
        visit(100, value);
        continue;
      }
      if (position === -1) {
        position = 0;
        cumulative += entries[0][1];
        value = this.#valueAt(entries[0][0]);
      }
      for (;;) {
        const current = (100 * cumulative) / this.#total;
        if (next <= current) {
          visit(next, value);
          const half = 2 ** (Math.trunc(Math.log(100 / (100 - next)) / Math.log(2)) + 1);
          next += 100 / half;
          break;
        }
        position++;
        cumulative += entries[position][1];
        value = this.#valueAt(entries[position][0]);
      }
    }
  }

  percentiles(map) {
    this.#eachPercentile((percentile, value) => map.set(percentile, value));
  }

  percentilesBigInt(map) {
    this.#eachPercentile((percentile, value) => map.set(percentile, toBig(value)));
  }
}

for (const name of [
  'cdf', 'countAt', 'meanCI', 'ksTest', 'welchTest', 'mannWhitneyTest', 'cohensD', 'cliffsD', 'kurtosis', 'skewness', 'linearBuckets',
  'logBuckets', 'percentileCI', 'percentilesAt', 'qrde',
]) {
  Object.defineProperty(Histogram.prototype, name, {
    __proto__: null,
    value: { [name]() { return host.notImplemented(`Histogram.${name}`); } }[name],
    writable: true,
    configurable: true,
  });
}

class SlidingWindowHistogram {
  #chunks;
  #timeBased;
  #rotateAt;
  #lowest;
  #highest;
  #figures;
  #windows = [];
  #filled = 0;
  #started = 0;

  constructor(lowest, highest, figures, chunks, timeBased, rotateAt) {
    this.#lowest = lowest;
    this.#highest = highest;
    this.#figures = figures;
    this.#chunks = chunks;
    this.#timeBased = timeBased;
    this.#rotateAt = Number(rotateAt);
    this.#windows.push(this.#fresh());
    this.#started = nowNs();
  }

  #fresh() {
    return new Histogram(this.#lowest, this.#highest, this.#figures, 0, 0);
  }

  #rotate() {
    const current = this.#windows[this.#windows.length - 1];
    const due = this.#timeBased ? nowNs() - this.#started >= this.#rotateAt : current.count() >= this.#rotateAt;
    if (!due) return;
    this.#windows.push(this.#fresh());
    if (this.#windows.length > this.#chunks) this.#windows.shift();
    this.#started = nowNs();
  }

  record(value) {
    this.#rotate();
    this.#windows[this.#windows.length - 1].record(value);
  }

  snapshot() {
    const merged = this.#fresh();
    for (const window of this.#windows) merged.add(window);
    return merged;
  }

  reset() {
    this.#windows = [this.#fresh()];
    this.#started = nowNs();
  }
}

class EventLoopDelayHistogram extends Histogram {
  #resolution;
  #perIteration;
  #timer;

  constructor(resolution, perIteration, lowest, highest, figures) {
    super(lowest, highest, figures, 0, 0);
    this.#resolution = resolution;
    this.#perIteration = perIteration;
  }

  #arm() {
    if (this.#perIteration) {
      this.#timer = globalThis.setImmediate(() => {
        this.recordDelta();
        this.#arm();
      });
    } else {
      this.#timer = globalThis.setInterval(() => this.recordDelta(), this.#resolution);
    }
    this.#timer.unref();
  }

  start() {
    if (this.#timer !== undefined) return false;
    this.recordDelta();
    this.#arm();
    return true;
  }

  stop() {
    if (this.#timer === undefined) return false;
    if (this.#perIteration) clearImmediate(this.#timer);
    else clearInterval(this.#timer);
    this.#timer = undefined;
    return true;
  }
}

const createELDHistogram = (resolution, samplePerIteration, lowest, highest, figures) =>
  new EventLoopDelayHistogram(resolution, !!samplePerIteration, lowest, highest, figures);

return { Histogram, SlidingWindowHistogram, createELDHistogram };
"##;

const CONSTANTS: [(&str, f64); 24] = [
    ("NODE_PERFORMANCE_ENTRY_TYPE_GC", 0.0),
    ("NODE_PERFORMANCE_ENTRY_TYPE_HTTP", 1.0),
    ("NODE_PERFORMANCE_ENTRY_TYPE_HTTP2", 2.0),
    ("NODE_PERFORMANCE_ENTRY_TYPE_NET", 3.0),
    ("NODE_PERFORMANCE_ENTRY_TYPE_DNS", 4.0),
    ("NODE_PERFORMANCE_MILESTONE_TIME_ORIGIN_TIMESTAMP", 0.0),
    ("NODE_PERFORMANCE_MILESTONE_TIME_ORIGIN", 1.0),
    ("NODE_PERFORMANCE_MILESTONE_ENVIRONMENT", 2.0),
    ("NODE_PERFORMANCE_MILESTONE_NODE_START", 3.0),
    ("NODE_PERFORMANCE_MILESTONE_V8_START", 4.0),
    ("NODE_PERFORMANCE_MILESTONE_LOOP_START", 5.0),
    ("NODE_PERFORMANCE_MILESTONE_LOOP_EXIT", 6.0),
    ("NODE_PERFORMANCE_MILESTONE_BOOTSTRAP_COMPLETE", 7.0),
    ("NODE_PERFORMANCE_GC_MAJOR", 4.0),
    ("NODE_PERFORMANCE_GC_MINOR", 1.0),
    ("NODE_PERFORMANCE_GC_INCREMENTAL", 8.0),
    ("NODE_PERFORMANCE_GC_WEAKCB", 16.0),
    ("NODE_PERFORMANCE_GC_FLAGS_NO", 0.0),
    ("NODE_PERFORMANCE_GC_FLAGS_CONSTRUCT_RETAINED", 2.0),
    ("NODE_PERFORMANCE_GC_FLAGS_FORCED", 4.0),
    (
        "NODE_PERFORMANCE_GC_FLAGS_SYNCHRONOUS_PHANTOM_PROCESSING",
        8.0,
    ),
    ("NODE_PERFORMANCE_GC_FLAGS_ALL_AVAILABLE_GARBAGE", 16.0),
    ("NODE_PERFORMANCE_GC_FLAGS_ALL_EXTERNAL_MEMORY", 32.0),
    ("NODE_PERFORMANCE_GC_FLAGS_SCHEDULE_IDLE", 64.0),
];

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let constants = scope.new_object()?;
    for (name, value) in CONSTANTS {
        scope.set_number(constants, name, value)?;
    }
    scope.set_named(exports, "constants", constants)?;

    let buffer = scope.new_array_buffer(MILESTONE_COUNT * 8)?;
    let milestones = scope.new_typed_array(TypedArrayKind::Float64, buffer, 0, MILESTONE_COUNT)?;
    let origin_micros = wall_clock_micros_at_start();
    let initial = [origin_micros, 0.0, 0.0, 0.0, 0.0, -1.0, -1.0, -1.0];
    scope.with_bytes(milestones, &mut |bytes: &mut [u8]| {
        for (slot, value) in bytes.as_chunks_mut::<8>().0.iter_mut().zip(initial) {
            slot.copy_from_slice(&value.to_ne_bytes());
        }
    });
    scope.set_named(exports, "milestones", milestones)?;
    let handle = scope.persist(milestones, 1)?;
    scope.store_host_data(STATE_KEY, PerformanceState { milestones: handle });

    let counts = scope.new_array_buffer(ENTRY_TYPE_COUNT * 4)?;
    let observer_counts =
        scope.new_typed_array(TypedArrayKind::Uint32, counts, 0, ENTRY_TYPE_COUNT)?;
    scope.set_named(exports, "observerCounts", observer_counts)?;

    scope.set_method(exports, "now", 0, now)?;
    scope.set_method(exports, "getTimeOrigin", 0, time_origin)?;
    scope.set_method(exports, "getTimeOriginTimestamp", 0, time_origin_timestamp)?;
    scope.set_method(exports, "markBootstrapComplete", 0, mark_bootstrap_complete)?;
    scope.set_method(exports, "loopIdleTime", 0, loop_idle_time)?;
    for name in [
        "setupObservers",
        "installGarbageCollectionTracking",
        "removeGarbageCollectionTracking",
        "notify",
    ] {
        scope.set_method(exports, name, 1, ignore)?;
    }
    define_histograms(scope, exports)
}

/// Compiles the histogram handles and defines them on the exports object.
fn define_histograms(scope: &mut dyn Scope, exports: Value) -> JsResult<()> {
    let host = scope.new_object()?;
    scope.set_method(host, "now", 0, now)?;
    scope.set_method(host, "notImplemented", 1, not_implemented)?;
    let factory = scope.compile_function(
        &["host"],
        HISTOGRAM_SOURCE,
        &ScriptOptions::new("node:internal/nurt/histogram").strict(),
    )?;
    let receiver = scope.undefined();
    let members = scope.call(factory, receiver, &[host])?;
    for name in ["Histogram", "SlidingWindowHistogram", "createELDHistogram"] {
        let value = scope.get_named(members, name)?;
        scope.set_named(exports, name, value)?;
    }
    Ok(())
}

/// Microseconds since the epoch at the moment the process started.
fn wall_clock_micros_at_start() -> f64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64());
    (now - process_uptime_seconds()) * 1_000_000.0
}

/// Returns the time elapsed since process start in milliseconds.
fn now(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.number(process_uptime_seconds() * 1000.0))
}

/// Returns the time origin of the performance timeline, which is zero.
fn time_origin(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.number(0.0))
}

/// Returns the wall-clock time of the process start in milliseconds.
fn time_origin_timestamp(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.number(wall_clock_micros_at_start() / 1000.0))
}

/// Records in the shared state that the bootstrap phase has completed.
fn mark_bootstrap_complete(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let state = scope
        .host_data_as::<PerformanceState>(STATE_KEY)
        .ok_or_else(|| errors::invalid_state("the performance binding is not registered"))?;
    if let Some(milestones) = scope.persistent_get(state.milestones) {
        let nanoseconds = process_uptime_seconds() * 1_000_000_000.0;
        scope.with_bytes(milestones, &mut |bytes: &mut [u8]| {
            let at = MILESTONE_BOOTSTRAP_COMPLETE * 8;
            if let Some(slot) = bytes.get_mut(at..at + 8) {
                slot.copy_from_slice(&nanoseconds.to_ne_bytes());
            }
        });
    }
    Ok(scope.undefined())
}

/// Returns the idle time of the event loop, which is zero.
fn loop_idle_time(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.number(0.0))
}

/// Accepts the call and returns undefined without any effect.
fn ignore(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

/// Throws `ERR_METHOD_NOT_IMPLEMENTED` for the feature named by the argument.
fn not_implemented(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    Err(errors::method_not_implemented(&name))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
