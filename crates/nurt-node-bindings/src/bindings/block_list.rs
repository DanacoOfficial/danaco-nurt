// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/block_list.rs
// Responsibility:   The internalBinding('block_list') binding: the SocketAddress and BlockList handles of net.SocketAddress and net.BlockList.
// Dependencies:     nurt_js, crate::environment
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `block_list` binding.
//!
//! `internal/socketaddress` and `internal/blocklist` wrap the two handle
//! classes of this binding:
//!
//! * `SocketAddress(address, port, type, flowlabel)` parses an IPv4 or IPv6
//!   address (`type` is `AF_INET` or `AF_INET6`) and fails with
//!   `ERR_INVALID_ADDRESS` for text that is not an address of the family;
//!   `detail(target)` fills `address` (the canonical text), `port`, `family`
//!   and `flowlabel` of `target`.
//! * `BlockList` keeps rules of three kinds: an address, a range and a subnet.
//!   `check` and `checkString` match an address against the rules; an IPv4
//!   address matches an IPv6 rule through its IPv4-mapped form and the reverse.
//!   `getRules` lists the rules, the newest first, in the text form of Node:
//!   `Address: IPv4 1.2.3.4`, `Range: IPv4 1.2.3.4-1.2.3.10`,
//!   `Subnet: IPv6 2001:db8::/32`.

use nurt_js::{JsResult, Scope, ScopeExt, ScriptOptions, Value};

use crate::environment::Environment;

/// Value of `AF_INET` on the platform.
const AF_INET: f64 = 2.0;
/// Value of `AF_INET6` on the platform.
#[cfg(target_os = "linux")]
const AF_INET6: f64 = 10.0;
/// Value of `AF_INET6` on the platform.
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))]
const AF_INET6: f64 = 30.0;
/// Value of `AF_INET6` on the platform.
#[cfg(windows)]
const AF_INET6: f64 = 23.0;
/// Value of `AF_INET6` on the platform.
#[cfg(not(any(
    target_os = "linux",
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    windows
)))]
const AF_INET6: f64 = 10.0;

/// The handle classes. It is the body of a function with the parameters
/// `AF_INET` and `AF_INET6` that returns `{ SocketAddress, BlockList }`.
pub const BLOCK_LIST_SOURCE: &str = r##"
'use strict';
const parseV4 = (text) => {
  const parts = text.split('.');
  if (parts.length !== 4) return undefined;
  let value = 0n;
  for (const part of parts) {
    if (!/^[0-9]{1,3}$/.test(part)) return undefined;
    const octet = Number(part);
    if (octet > 255) return undefined;
    value = (value << 8n) | BigInt(octet);
  }
  return value;
};
const parseV6 = (text) => {
  const zone = text.indexOf('%');
  if (zone !== -1) text = text.slice(0, zone);
  let tail = [];
  const lastColon = text.lastIndexOf(':');
  if (text.indexOf('.', lastColon) !== -1) {
    const v4 = parseV4(text.slice(lastColon + 1));
    if (v4 === undefined) return undefined;
    tail = [Number(v4 >> 16n), Number(v4 & 0xffffn)];
    text = text.slice(0, lastColon + 1) + (text[lastColon - 1] === ':' ? '' : '0');
    if (text.endsWith(':0')) {
      text = text.slice(0, -2);
      if (text.endsWith(':')) text += ':';
    }
  }
  const halves = text.split('::');
  if (halves.length > 2) return undefined;
  const groups = (part) => (part === '' ? [] : part.split(':'));
  const head = groups(halves[0]);
  const rest = halves.length === 2 ? groups(halves[1]) : [];
  const words = [];
  for (const group of [...head, ...rest]) {
    if (!/^[0-9a-fA-F]{1,4}$/.test(group)) return undefined;
  }
  const total = head.length + rest.length + tail.length;
  if (halves.length === 1 && total !== 8) return undefined;
  if (halves.length === 2 && total > 7) return undefined;
  for (const group of head) words.push(parseInt(group, 16));
  if (halves.length === 2) for (let i = 0; i < 8 - total; i++) words.push(0);
  for (const group of rest) words.push(parseInt(group, 16));
  words.push(...tail);
  if (words.length !== 8) return undefined;
  let value = 0n;
  for (const word of words) value = (value << 16n) | BigInt(word);
  return value;
};
const formatV4 = (value) => [24n, 16n, 8n, 0n].map((shift) => Number((value >> shift) & 0xffn)).join('.');
const formatV6 = (value) => {
  const words = [];
  for (let i = 7; i >= 0; i--) words.push(Number((value >> BigInt(i * 16)) & 0xffffn));
  let bestStart = -1;
  let bestLength = 0;
  for (let i = 0; i < 8;) {
    if (words[i] !== 0) {
      i++;
      continue;
    }
    let j = i;
    while (j < 8 && words[j] === 0) j++;
    if (j - i > bestLength && j - i >= 2) {
      bestStart = i;
      bestLength = j - i;
    }
    i = j;
  }
  const hex = words.map((word) => word.toString(16));
  if (bestStart === -1) return hex.join(':');
  return hex.slice(0, bestStart).join(':') + '::' + hex.slice(bestStart + bestLength).join(':');
};
const parse = (text, family) => (family === AF_INET ? parseV4(String(text)) : parseV6(String(text)));
const format = (value, family) => (family === AF_INET ? formatV4(value) : formatV6(value));
const invalidAddress = () => {
  const error = new Error('Invalid socket address');
  error.code = 'ERR_INVALID_ADDRESS';
  return error;
};
const handles = new WeakMap();
class SocketAddress {
  constructor(address, port, type, flowlabel) {
    const family = type === AF_INET ? AF_INET : AF_INET6;
    const value = parse(address, family);
    if (value === undefined) throw invalidAddress();
    handles.set(this, { family, value, port: port & 0xffff, flowlabel: flowlabel >>> 0 });
  }
  detail(target) {
    const state = handles.get(this);
    target.address = format(state.value, state.family);
    target.port = state.port;
    target.family = state.family;
    target.flowlabel = state.flowlabel;
    return target;
  }
  flowlabel() {
    return handles.get(this).flowlabel;
  }
}
const stateOf = (handle) => {
  const state = handles.get(handle);
  if (state === undefined) throw new TypeError('Invalid SocketAddress handle');
  return state;
};
const MAPPED = 0xffff00000000n;
const as = (address, family) => {
  if (address.family === family) return address.value;
  if (family === AF_INET6) return MAPPED | address.value;
  if ((address.value >> 32n) === 0xffffn) return address.value & 0xffffffffn;
  return undefined;
};
const bits = (family) => (family === AF_INET ? 32n : 128n);
const label = (family) => (family === AF_INET ? 'IPv4' : 'IPv6');
class BlockList {
  #rules = [];
  addAddress(handle) {
    const state = stateOf(handle);
    this.#rules.unshift({ kind: 'address', family: state.family, start: state.value });
  }
  addAddresses(list) {
    for (const handle of list) this.addAddress(handle);
  }
  addRange(startHandle, endHandle) {
    const start = stateOf(startHandle);
    const end = stateOf(endHandle);
    if (start.family !== end.family || start.value > end.value) return false;
    this.#rules.unshift({ kind: 'range', family: start.family, start: start.value, end: end.value });
    return true;
  }
  addSubnet(handle, prefix) {
    const state = stateOf(handle);
    const width = bits(state.family);
    const length = BigInt(prefix);
    const mask = length === 0n ? 0n : ((1n << width) - 1n) ^ ((1n << (width - length)) - 1n);
    this.#rules.unshift({ kind: 'subnet', family: state.family, start: state.value & mask, mask, prefix: Number(prefix) });
  }
  #remove(test) {
    const before = this.#rules.length;
    this.#rules = this.#rules.filter((rule) => !test(rule));
    return this.#rules.length !== before;
  }
  removeAddress(handle) {
    const state = stateOf(handle);
    return this.#remove((rule) => rule.kind === 'address' && rule.family === state.family && rule.start === state.value);
  }
  removeRange(startHandle, endHandle) {
    const start = stateOf(startHandle);
    const end = stateOf(endHandle);
    return this.#remove((rule) => rule.kind === 'range' && rule.family === start.family && rule.start === start.value && rule.end === end.value);
  }
  removeSubnet(handle, prefix) {
    const state = stateOf(handle);
    return this.#remove((rule) => rule.kind === 'subnet' && rule.family === state.family && rule.prefix === Number(prefix) && rule.start === (state.value & rule.mask));
  }
  #matches(address) {
    for (const rule of this.#rules) {
      const value = as(address, rule.family);
      if (value === undefined) continue;
      if (rule.kind === 'address' && value === rule.start) return true;
      if (rule.kind === 'range' && value >= rule.start && value <= rule.end) return true;
      if (rule.kind === 'subnet' && (value & rule.mask) === rule.start) return true;
    }
    return false;
  }
  check(handle) {
    return this.#matches(stateOf(handle));
  }
  checkString(text, type) {
    const family = type === AF_INET ? AF_INET : AF_INET6;
    const value = parse(text, family);
    if (value === undefined) return false;
    return this.#matches({ family, value });
  }
  clear() {
    this.#rules = [];
  }
  getRules() {
    return this.#rules.map((rule) => {
      const name = label(rule.family);
      if (rule.kind === 'address') return `Address: ${name} ${format(rule.start, rule.family)}`;
      if (rule.kind === 'range') return `Range: ${name} ${format(rule.start, rule.family)}-${format(rule.end, rule.family)}`;
      return `Subnet: ${name} ${format(rule.start, rule.family)}/${rule.prefix}`;
    });
  }
  getSize() {
    return this.#rules.length;
  }
}
return { SocketAddress, BlockList };
"##;

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let factory = scope.compile_function(
        &["AF_INET", "AF_INET6"],
        BLOCK_LIST_SOURCE,
        &ScriptOptions::new("node:internal/nurt/block_list").strict(),
    )?;
    let receiver = scope.undefined();
    let inet = scope.number(AF_INET);
    let inet6 = scope.number(AF_INET6);
    let classes = scope.call(factory, receiver, &[inet, inet6])?;
    let socket_address = scope.get_named(classes, "SocketAddress")?;
    let block_list = scope.get_named(classes, "BlockList")?;
    scope.set_named(exports, "SocketAddress", socket_address)?;
    scope.set_named(exports, "BlockList", block_list)?;
    scope.set_number(exports, "AF_INET", AF_INET)?;
    scope.set_number(exports, "AF_INET6", AF_INET6)?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
