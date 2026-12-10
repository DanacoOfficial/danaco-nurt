// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/serdes.rs
// Responsibility:   The internalBinding('serdes') binding: the Serializer and Deserializer classes of the V8 wire format, version 15.
// Dependencies:     nurt_js, crate::bindings::messaging, crate::environment
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `serdes` binding.
//!
//! `lib/v8.js` reads `Serializer` and `Deserializer` from this binding and
//! extends them as `DefaultSerializer` and `DefaultDeserializer`. Both classes
//! are JavaScript classes in [`SERDES_SOURCE`], so a subclass works without
//! native support. A native helper reports the internal class of an object.
//!
//! The format is the V8 value serialization format, version 15. The writer
//! emits version 15; the reader accepts versions 13 to 15. A malformed input
//! fails with `Error: Unable to deserialize cloned data.`; an unsupported
//! version fails with `Error: Unable to deserialize cloned data due to invalid
//! or unsupported version.`. A value that cannot be cloned fails with the error
//! that `Serializer.prototype._getDataCloneError` builds.

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, ScriptOptions, Value};

use crate::bindings::messaging::class_name;
use crate::environment::Environment;

/// The serializer and the deserializer. It is the body of a function with the
/// parameter `classOf` that returns `{ Serializer, Deserializer }`.
pub const SERDES_SOURCE: &str = r##"
'use strict';
const kVersion = 15;
const kMinVersion = 13;
const hasOwn = Object.prototype.hasOwnProperty;
const scratch = new DataView(new ArrayBuffer(8));
const ch = (text) => text.charCodeAt(0);
const T = {
  padding: 0, verify: ch('?'), undefined: ch('_'), null: ch('0'), true: ch('T'), false: ch('F'),
  int32: ch('I'), uint32: ch('U'), double: ch('N'), bigint: ch('Z'),
  utf8: ch('S'), oneByte: ch('"'), twoByte: ch('c'), ref: ch('^'),
  beginObject: ch('o'), endObject: ch('{'), beginSparse: ch('a'), endSparse: ch('@'),
  beginDense: ch('A'), endDense: ch('$'), hole: ch('-'), date: ch('D'),
  trueObject: ch('y'), falseObject: ch('x'), numberObject: ch('n'), bigintObject: ch('z'),
  stringObject: ch('s'), regexp: ch('R'), beginMap: ch(';'), endMap: ch(':'),
  beginSet: ch("'"), endSet: ch(','), arrayBuffer: ch('B'), resizable: ch('~'),
  transfer: ch('t'), shared: ch('u'), view: ch('V'), host: ch('\\'), error: ch('r'),
};
const E = { message: ch('m'), stack: ch('s'), cause: ch('c'), end: ch('.') };
const errorTags = { __proto__: null, EvalError: ch('E'), RangeError: ch('R'), ReferenceError: ch('F'), SyntaxError: ch('S'), TypeError: ch('T'), URIError: ch('U') };
const errorByTag = { __proto__: null };
for (const name of Object.keys(errorTags)) errorByTag[errorTags[name]] = name;
const viewTags = { __proto__: null, Int8Array: 'b', Uint8Array: 'B', Uint8ClampedArray: 'C', Int16Array: 'w', Uint16Array: 'W', Int32Array: 'd', Uint32Array: 'D', Float16Array: 'h', Float32Array: 'f', Float64Array: 'F', BigInt64Array: 'q', BigUint64Array: 'Q', DataView: '?' };
const viewByTag = { __proto__: null };
for (const name of Object.keys(viewTags)) viewByTag[ch(viewTags[name])] = name;
const regexpFlags = [['g', 1], ['i', 2], ['m', 4], ['y', 8], ['u', 16], ['s', 32], ['d', 128], ['v', 256]];
const TypedArrayPrototype = Object.getPrototypeOf(Uint8Array.prototype);
const getter = (proto, name) => Object.getOwnPropertyDescriptor(proto, name).get;
const taBuffer = getter(TypedArrayPrototype, 'buffer');
const taOffset = getter(TypedArrayPrototype, 'byteOffset');
const taLength = getter(TypedArrayPrototype, 'byteLength');
const dvBuffer = getter(DataView.prototype, 'buffer');
const dvOffset = getter(DataView.prototype, 'byteOffset');
const dvLength = getter(DataView.prototype, 'byteLength');
const isViewKind = (kind) => kind in viewTags;
const viewParts = (view, kind) => kind === 'DataView'
  ? [dvBuffer.call(view), dvOffset.call(view), dvLength.call(view)]
  : [taBuffer.call(view), taOffset.call(view), taLength.call(view)];
const invalidArg = (message) => {
  const error = new TypeError(message);
  error.code = 'ERR_INVALID_ARG_TYPE';
  return error;
};
const describe = (input) => {
  if (typeof input === 'symbol') return String(input);
  const kind = classOf(input);
  if (kind === 'Function') return Function.prototype.toString.call(input);
  if (kind === 'Proxy') return '#<Object>';
  let name = 'Object';
  try {
    const ctor = input.constructor;
    if (typeof ctor === 'function' && ctor.name) name = ctor.name;
  } catch {
  }
  return `#<${name}>`;
};
const isIndexKey = (key) => /^(?:0|[1-9][0-9]*)$/.test(key) && Number(key) < 4294967295;
const toBuffer = (arrayBuffer, length) => {
  const B = globalThis.Buffer;
  if (typeof B === 'function' && typeof B.from === 'function') return B.from(arrayBuffer, 0, length);
  return new Uint8Array(arrayBuffer, 0, length);
};
class Serializer {
  #bytes = new Uint8Array(64);
  #length = 0;
  #ids = new Map();
  #nextId = 0;
  #transfer = new Map();
  #viewsAsHost = false;

  writeHeader() {
    this.#byte(0xFF);
    this.#varint(kVersion);
  }

  writeValue(value) {
    this.#write(value);
    return true;
  }

  releaseBuffer() {
    const length = this.#length;
    const arrayBuffer = this.#bytes.buffer.slice(0, length);
    this.#bytes = new Uint8Array(64);
    this.#length = 0;
    return toBuffer(arrayBuffer, length);
  }

  transferArrayBuffer(id, arrayBuffer) {
    if (classOf(arrayBuffer) !== 'ArrayBuffer') throw invalidArg('arrayBuffer must be an ArrayBuffer');
    this.#transfer.set(arrayBuffer, id >>> 0);
  }

  writeUint32(value) {
    this.#varint(value >>> 0);
  }

  writeUint64(hi, lo) {
    let value = (BigInt(hi >>> 0) << 32n) | BigInt(lo >>> 0);
    while (value >= 0x80n) {
      this.#byte(Number(value & 0x7Fn) | 0x80);
      value >>= 7n;
    }
    this.#byte(Number(value));
  }

  writeDouble(value) {
    this.#double(Number(value));
  }

  writeRawBytes(source) {
    if (!ArrayBuffer.isView(source)) throw invalidArg('source must be a TypedArray or a DataView');
    const [buffer, offset, length] = viewParts(source, classOf(source));
    this.#raw(new Uint8Array(buffer, offset, length));
  }

  _setTreatArrayBufferViewsAsHostObjects(flag) {
    this.#viewsAsHost = flag === true;
  }

  #reserve(extra) {
    const needed = this.#length + extra;
    if (needed <= this.#bytes.length) return;
    let size = this.#bytes.length * 2;
    while (size < needed) size *= 2;
    const next = new Uint8Array(size);
    next.set(this.#bytes.subarray(0, this.#length));
    this.#bytes = next;
  }

  #byte(value) {
    this.#reserve(1);
    this.#bytes[this.#length++] = value;
  }

  #raw(bytes) {
    this.#reserve(bytes.length);
    this.#bytes.set(bytes, this.#length);
    this.#length += bytes.length;
  }

  #varint(value) {
    while (value >= 0x80) {
      this.#byte((value % 0x80) | 0x80);
      value = Math.floor(value / 0x80);
    }
    this.#byte(value);
  }

  #double(value) {
    scratch.setFloat64(0, value, true);
    this.#raw(new Uint8Array(scratch.buffer, 0, 8));
  }

  #cloneError(message) {
    const make = this._getDataCloneError;
    if (typeof make === 'function') return make.call(this, message);
    return new Error(message);
  }

  #number(value) {
    if (Number.isInteger(value) && value >= -1073741824 && value <= 1073741823 && !Object.is(value, -0)) {
      this.#byte(T.int32);
      this.#varint(((value << 1) ^ (value >> 31)) >>> 0);
    } else {
      this.#byte(T.double);
      this.#double(value);
    }
  }

  #string(text) {
    const length = text.length;
    let oneByte = true;
    for (let i = 0; i < length; i++) {
      if (text.charCodeAt(i) > 0xFF) {
        oneByte = false;
        break;
      }
    }
    if (oneByte) {
      this.#byte(T.oneByte);
      this.#varint(length);
      this.#reserve(length);
      for (let i = 0; i < length; i++) this.#bytes[this.#length++] = text.charCodeAt(i);
      return;
    }
    const byteLength = length * 2;
    let varintSize = 1;
    for (let rest = byteLength; rest >= 0x80; rest = Math.floor(rest / 0x80)) varintSize++;
    if ((this.#length + 1 + varintSize) & 1) this.#byte(T.padding);
    this.#byte(T.twoByte);
    this.#varint(byteLength);
    this.#reserve(byteLength);
    for (let i = 0; i < length; i++) {
      const unit = text.charCodeAt(i);
      this.#bytes[this.#length++] = unit & 0xFF;
      this.#bytes[this.#length++] = unit >> 8;
    }
  }

  #bigint(value) {
    let sign = 0;
    if (value < 0n) {
      sign = 1;
      value = -value;
    }
    const bytes = [];
    while (value > 0n) {
      bytes.push(Number(value & 0xFFn));
      value >>= 8n;
    }
    while (bytes.length % 8 !== 0) bytes.push(0);
    this.#varint(bytes.length * 2 + sign);
    this.#raw(bytes);
  }

  #write(value) {
    switch (typeof value) {
      case 'undefined': return this.#byte(T.undefined);
      case 'boolean': return this.#byte(value ? T.true : T.false);
      case 'number': return this.#number(value);
      case 'bigint':
        this.#byte(T.bigint);
        return this.#bigint(value);
      case 'string': return this.#string(value);
      case 'symbol': throw this.#cloneError(describe(value) + ' could not be cloned.');
    }
    if (value === null) return this.#byte(T.null);
    const kind = classOf(value);
    if (isViewKind(kind) && !this.#viewsAsHost && !this.#ids.has(value)) {
      this.#receiver(viewParts(value, kind)[0]);
    }
    return this.#receiver(value, kind);
  }

  #properties(object, keys) {
    let count = 0;
    for (const key of keys) {
      if (!hasOwn.call(object, key)) continue;
      const content = object[key];
      if (isIndexKey(key)) this.#number(Number(key));
      else this.#string(key);
      this.#write(content);
      count++;
    }
    return count;
  }

  #receiver(value, kind = classOf(value)) {
    const known = this.#ids.get(value);
    if (known !== undefined) {
      this.#byte(T.ref);
      this.#varint(known);
      return;
    }
    this.#ids.set(value, this.#nextId++);
    if (isViewKind(kind)) {
      if (this.#viewsAsHost) return this.#host(value);
      const [, offset, length] = viewParts(value, kind);
      this.#byte(T.view);
      this.#varint(ch(viewTags[kind]));
      this.#varint(offset);
      this.#varint(length);
      this.#varint(0);
      return;
    }
    switch (kind) {
      case 'Array': return this.#array(value);
      case 'Plain':
      case 'Arguments': {
        this.#byte(T.beginObject);
        const count = this.#properties(value, Object.keys(value));
        this.#byte(T.endObject);
        return this.#varint(count);
      }
      case 'Date':
        this.#byte(T.date);
        return this.#double(Date.prototype.getTime.call(value));
      case 'BooleanObject':
        return this.#byte(Boolean.prototype.valueOf.call(value) ? T.trueObject : T.falseObject);
      case 'NumberObject':
        this.#byte(T.numberObject);
        return this.#double(Number.prototype.valueOf.call(value));
      case 'BigIntObject':
        this.#byte(T.bigintObject);
        return this.#bigint(BigInt.prototype.valueOf.call(value));
      case 'StringObject':
        this.#byte(T.stringObject);
        return this.#string(String.prototype.valueOf.call(value));
      case 'RegExp': {
        this.#byte(T.regexp);
        this.#string(value.source);
        const flags = String(value.flags);
        let bits = 0;
        for (const [letter, bit] of regexpFlags) if (flags.includes(letter)) bits |= bit;
        return this.#varint(bits);
      }
      case 'Map': {
        const entries = [...Map.prototype.entries.call(value)];
        this.#byte(T.beginMap);
        for (const [key, content] of entries) {
          this.#write(key);
          this.#write(content);
        }
        this.#byte(T.endMap);
        return this.#varint(entries.length * 2);
      }
      case 'Set': {
        const items = [...Set.prototype.values.call(value)];
        this.#byte(T.beginSet);
        for (const item of items) this.#write(item);
        this.#byte(T.endSet);
        return this.#varint(items.length);
      }
      case 'ArrayBuffer': return this.#arrayBuffer(value);
      case 'SharedArrayBuffer': {
        const getId = this._getSharedArrayBufferId;
        if (typeof getId !== 'function') throw this.#cloneError(describe(value) + ' could not be cloned.');
        const id = getId.call(this, value) >>> 0;
        this.#byte(T.shared);
        return this.#varint(id);
      }
      case 'Error': return this.#error(value);
      default:
        throw this.#cloneError(describe(value) + ' could not be cloned.');
    }
  }

  #host(value) {
    this.#byte(T.host);
    const write = this._writeHostObject;
    if (typeof write !== 'function') throw this.#cloneError(describe(value) + ' could not be cloned.');
    write.call(this, value);
  }

  #array(value) {
    const length = value.length >>> 0;
    let dense = true;
    for (let i = 0; i < length; i++) {
      if (!hasOwn.call(value, i)) {
        dense = false;
        break;
      }
    }
    if (dense) {
      this.#byte(T.beginDense);
      this.#varint(length);
      for (let i = 0; i < length; i++) this.#write(value[i]);
      const count = this.#properties(value, Object.keys(value).filter((key) => !isIndexKey(key)));
      this.#byte(T.endDense);
      this.#varint(count);
      return this.#varint(length);
    }
    this.#byte(T.beginSparse);
    this.#varint(length);
    const count = this.#properties(value, Object.keys(value));
    this.#byte(T.endSparse);
    this.#varint(count);
    return this.#varint(length);
  }

  #arrayBuffer(value) {
    const id = this.#transfer.get(value);
    if (id !== undefined) {
      this.#byte(T.transfer);
      return this.#varint(id);
    }
    if (value.detached) throw this.#cloneError('An ArrayBuffer is detached and could not be cloned.');
    const length = value.byteLength;
    if (value.resizable) {
      this.#byte(T.resizable);
      this.#varint(length);
      this.#varint(value.maxByteLength);
    } else {
      this.#byte(T.arrayBuffer);
      this.#varint(length);
    }
    this.#raw(new Uint8Array(value, 0, length));
  }

  #error(value) {
    const message = Object.getOwnPropertyDescriptor(value, 'message');
    const cause = Object.getOwnPropertyDescriptor(value, 'cause');
    this.#byte(T.error);
    const tag = errorTags[String(value.name)];
    if (tag !== undefined) this.#varint(tag);
    if (message !== undefined && hasOwn.call(message, 'value')) {
      this.#varint(E.message);
      this.#string(String(message.value));
    }
    const stack = value.stack;
    if (typeof stack === 'string') {
      this.#varint(E.stack);
      this.#string(stack);
    }
    if (cause !== undefined && hasOwn.call(cause, 'value')) {
      this.#varint(E.cause);
      this.#write(cause.value);
    }
    this.#varint(E.end);
  }
}
const FAIL = Symbol('serdes.fail');
const fail = () => {
  throw FAIL;
};
const define = (target, key, value) => {
  try {
    Object.defineProperty(target, key, { __proto__: null, value, writable: true, enumerable: true, configurable: true });
  } catch {
    fail();
  }
};
const fromCodes = (codes) => {
  let text = '';
  for (let i = 0; i < codes.length; i += 8192) text += String.fromCharCode.apply(null, codes.slice(i, i + 8192));
  return text;
};
const decodeUtf8 = (bytes) => {
  const units = [];
  for (let i = 0; i < bytes.length;) {
    const first = bytes[i];
    let point = 0xFFFD;
    let size = 1;
    if (first < 0x80) {
      point = first;
    } else if (first >= 0xC2 && first <= 0xDF && i + 1 < bytes.length && (bytes[i + 1] & 0xC0) === 0x80) {
      point = ((first & 0x1F) << 6) | (bytes[i + 1] & 0x3F);
      size = 2;
    } else if (first >= 0xE0 && first <= 0xEF && i + 2 < bytes.length && (bytes[i + 1] & 0xC0) === 0x80 && (bytes[i + 2] & 0xC0) === 0x80) {
      const candidate = ((first & 0x0F) << 12) | ((bytes[i + 1] & 0x3F) << 6) | (bytes[i + 2] & 0x3F);
      if (candidate >= 0x800 && (candidate < 0xD800 || candidate > 0xDFFF)) {
        point = candidate;
        size = 3;
      }
    } else if (first >= 0xF0 && first <= 0xF4 && i + 3 < bytes.length && (bytes[i + 1] & 0xC0) === 0x80 && (bytes[i + 2] & 0xC0) === 0x80 && (bytes[i + 3] & 0xC0) === 0x80) {
      const candidate = ((first & 0x07) << 18) | ((bytes[i + 1] & 0x3F) << 12) | ((bytes[i + 2] & 0x3F) << 6) | (bytes[i + 3] & 0x3F);
      if (candidate >= 0x10000 && candidate <= 0x10FFFF) {
        point = candidate;
        size = 4;
      }
    }
    if (point > 0xFFFF) {
      point -= 0x10000;
      units.push(0xD800 + (point >> 10), 0xDC00 + (point & 0x3FF));
    } else {
      units.push(point);
    }
    i += size;
  }
  return fromCodes(units);
};

class Deserializer {
  #bytes;
  #position = 0;
  #version = 0;
  #ids = new Map();
  #nextId = 0;
  #transfer = new Map();

  constructor(buffer) {
    if (!ArrayBuffer.isView(buffer)) throw invalidArg('buffer must be a TypedArray or a DataView');
    this.buffer = buffer;
    const [arrayBuffer, offset, length] = viewParts(buffer, classOf(buffer));
    this.#bytes = new Uint8Array(arrayBuffer, offset, length);
  }

  readHeader() {
    if (this.#position < this.#bytes.length && this.#bytes[this.#position] === 0xFF) {
      this.#position++;
      const version = this.#tryVarint();
      if (version !== undefined) this.#version = version;
    }
    if (this.#version < kMinVersion || this.#version > kVersion) {
      throw new Error('Unable to deserialize cloned data due to invalid or unsupported version.');
    }
    return true;
  }

  readValue() {
    try {
      return this.#readObject();
    } catch (error) {
      if (error === FAIL) throw new Error('Unable to deserialize cloned data.');
      throw error;
    }
  }

  getWireFormatVersion() {
    return this.#version;
  }

  transferArrayBuffer(id, arrayBuffer) {
    const kind = classOf(arrayBuffer);
    if (kind !== 'ArrayBuffer' && kind !== 'SharedArrayBuffer') {
      throw invalidArg('arrayBuffer must be an ArrayBuffer or SharedArrayBuffer');
    }
    this.#transfer.set(id >>> 0, arrayBuffer);
  }

  readUint32() {
    const value = this.#tryVarint();
    if (value === undefined) throw new Error('ReadUint32() failed');
    return value;
  }

  readUint64() {
    let value = 0n;
    let shift = 0n;
    for (;;) {
      if (this.#position >= this.#bytes.length) throw new Error('ReadUint64() failed');
      const byte = this.#bytes[this.#position++];
      if (shift < 64n) value |= BigInt(byte & 0x7F) << shift;
      shift += 7n;
      if ((byte & 0x80) === 0) break;
    }
    value &= 0xFFFFFFFFFFFFFFFFn;
    return [Number(value >> 32n), Number(value & 0xFFFFFFFFn)];
  }

  readDouble() {
    if (this.#position + 8 > this.#bytes.length) throw new Error('ReadDouble() failed');
    return this.#double();
  }

  _readRawBytes(length) {
    length = Number(length);
    if (!(length >= 0) || this.#position + length > this.#bytes.length) throw new Error('ReadRawBytes() failed');
    const offset = this.#position;
    this.#position += length;
    return offset;
  }

  #tryVarint() {
    let value = 0;
    let shift = 0;
    for (;;) {
      if (this.#position >= this.#bytes.length) return undefined;
      const byte = this.#bytes[this.#position++];
      if (shift < 32) value += (byte & 0x7F) * 2 ** shift;
      shift += 7;
      if ((byte & 0x80) === 0) break;
    }
    return value % 4294967296;
  }

  #varint() {
    const value = this.#tryVarint();
    if (value === undefined) fail();
    return value;
  }

  #double() {
    if (this.#position + 8 > this.#bytes.length) fail();
    for (let i = 0; i < 8; i++) scratch.setUint8(i, this.#bytes[this.#position + i]);
    this.#position += 8;
    return scratch.getFloat64(0, true);
  }

  #take(length) {
    if (length > this.#bytes.length - this.#position) fail();
    const bytes = this.#bytes.subarray(this.#position, this.#position + length);
    this.#position += length;
    return bytes;
  }

  #peek() {
    let position = this.#position;
    while (position < this.#bytes.length && this.#bytes[position] === T.padding) position++;
    return position < this.#bytes.length ? this.#bytes[position] : undefined;
  }

  #tag() {
    const tag = this.#peek();
    if (tag === undefined) fail();
    while (this.#bytes[this.#position] === T.padding) this.#position++;
    this.#position++;
    return tag;
  }

  #readObject() {
    let result = this.#readInternal();
    const kind = classOf(result);
    if ((kind === 'ArrayBuffer' || kind === 'SharedArrayBuffer') && this.#peek() === T.view) {
      this.#tag();
      result = this.#readView(result);
    }
    return result;
  }

  #readString() {
    const value = this.#readObject();
    if (typeof value !== 'string') fail();
    return value;
  }

  #bigint() {
    const bitfield = this.#varint();
    const bytes = this.#take(bitfield >>> 1);
    let value = 0n;
    for (let i = bytes.length - 1; i >= 0; i--) value = (value << 8n) | BigInt(bytes[i]);
    return bitfield & 1 ? -value : value;
  }

  #register(value) {
    this.#ids.set(this.#nextId++, value);
    return value;
  }

  #readInternal() {
    const tag = this.#tag();
    switch (tag) {
      case T.verify:
        this.#varint();
        return this.#readObject();
      case T.undefined: return undefined;
      case T.null: return null;
      case T.true: return true;
      case T.false: return false;
      case T.int32: {
        const value = this.#varint();
        return (value >>> 1) ^ -(value & 1);
      }
      case T.uint32: return this.#varint();
      case T.double: return this.#double();
      case T.bigint: return this.#bigint();
      case T.utf8: return decodeUtf8(this.#take(this.#varint()));
      case T.oneByte: return fromCodes(Array.from(this.#take(this.#varint())));
      case T.twoByte: {
        const length = this.#varint();
        if (length & 1) fail();
        const bytes = this.#take(length);
        const units = new Array(length / 2);
        for (let i = 0; i < units.length; i++) units[i] = bytes[2 * i] | (bytes[2 * i + 1] << 8);
        return fromCodes(units);
      }
      case T.ref: {
        const id = this.#varint();
        if (!this.#ids.has(id)) fail();
        return this.#ids.get(id);
      }
      case T.beginObject: {
        const object = this.#register({});
        const count = this.#properties(object, T.endObject);
        if (this.#varint() !== count) fail();
        return object;
      }
      case T.beginDense: {
        const length = this.#varint();
        if (length > this.#bytes.length - this.#position) fail();
        const array = this.#register(new Array(length));
        for (let i = 0; i < length; i++) {
          if (this.#peek() === T.hole) {
            this.#tag();
            continue;
          }
          define(array, i, this.#readObject());
        }
        const count = this.#properties(array, T.endDense);
        if (this.#varint() !== count || this.#varint() !== length) fail();
        return array;
      }
      case T.beginSparse: {
        const length = this.#varint();
        const array = this.#register(new Array(length));
        const count = this.#properties(array, T.endSparse);
        if (this.#varint() !== count || this.#varint() !== length) fail();
        return array;
      }
      case T.date: {
        const id = this.#nextId++;
        const date = new Date(this.#double());
        this.#ids.set(id, date);
        return date;
      }
      case T.trueObject: return this.#register(Object(true));
      case T.falseObject: return this.#register(Object(false));
      case T.numberObject: {
        const id = this.#nextId++;
        const value = Object(this.#double());
        this.#ids.set(id, value);
        return value;
      }
      case T.bigintObject: {
        const id = this.#nextId++;
        const value = Object(this.#bigint());
        this.#ids.set(id, value);
        return value;
      }
      case T.stringObject: {
        const id = this.#nextId++;
        const value = Object(this.#readString());
        this.#ids.set(id, value);
        return value;
      }
      case T.regexp: {
        const id = this.#nextId++;
        const source = this.#readString();
        const bits = this.#varint();
        let flags = '';
        let known = 0;
        for (const [letter, bit] of regexpFlags) {
          known |= bit;
          if (bits & bit) flags += letter;
        }
        if (bits & ~known) fail();
        let value;
        try {
          value = new RegExp(source, flags);
        } catch {
          fail();
        }
        this.#ids.set(id, value);
        return value;
      }
      case T.beginMap: {
        const map = this.#register(new Map());
        let count = 0;
        while (this.#peek() !== T.endMap) {
          if (this.#peek() === undefined) fail();
          const key = this.#readObject();
          map.set(key, this.#readObject());
          count += 2;
        }
        this.#tag();
        if (this.#varint() !== count) fail();
        return map;
      }
      case T.beginSet: {
        const set = this.#register(new Set());
        let count = 0;
        while (this.#peek() !== T.endSet) {
          if (this.#peek() === undefined) fail();
          set.add(this.#readObject());
          count++;
        }
        this.#tag();
        if (this.#varint() !== count) fail();
        return set;
      }
      case T.arrayBuffer: {
        const id = this.#nextId++;
        const bytes = this.#take(this.#varint());
        const value = new ArrayBuffer(bytes.length);
        new Uint8Array(value).set(bytes);
        this.#ids.set(id, value);
        return value;
      }
      case T.resizable: {
        const id = this.#nextId++;
        const length = this.#varint();
        const max = this.#varint();
        if (length > max) fail();
        const bytes = this.#take(length);
        const value = new ArrayBuffer(length, { maxByteLength: max });
        new Uint8Array(value).set(bytes);
        this.#ids.set(id, value);
        return value;
      }
      case T.transfer:
      case T.shared: {
        const id = this.#nextId++;
        const key = this.#varint();
        if (!this.#transfer.has(key)) fail();
        const value = this.#transfer.get(key);
        this.#ids.set(id, value);
        return value;
      }
      case T.host: {
        const id = this.#nextId++;
        const read = this._readHostObject;
        if (typeof read !== 'function') fail();
        const value = read.call(this);
        if (value === null || (typeof value !== 'object' && typeof value !== 'function')) {
          throw new TypeError('readHostObject must return an object');
        }
        this.#ids.set(id, value);
        return value;
      }
      case T.error: return this.#readError();
      default:
        return fail();
    }
  }

  #properties(target, endTag) {
    let count = 0;
    for (;;) {
      const tag = this.#peek();
      if (tag === undefined) fail();
      if (tag === endTag) {
        this.#tag();
        return count;
      }
      const key = this.#readObject();
      if (typeof key !== 'string' && typeof key !== 'number') fail();
      define(target, key, this.#readObject());
      count++;
    }
  }

  #readView(buffer) {
    const subtag = this.#varint();
    const offset = this.#varint();
    const length = this.#varint();
    const flags = this.#version >= 14 ? this.#varint() : 0;
    const id = this.#nextId++;
    const name = viewByTag[subtag];
    const Constructor = name === undefined ? undefined : globalThis[name];
    if (typeof Constructor !== 'function') fail();
    const total = buffer.byteLength;
    if (offset > total || length > total - offset) fail();
    const tracking = (flags & 1) !== 0;
    let value;
    try {
      if (name === 'DataView') {
        value = tracking ? new DataView(buffer, offset) : new DataView(buffer, offset, length);
      } else {
        const size = Constructor.BYTES_PER_ELEMENT;
        if (offset % size !== 0 || length % size !== 0) fail();
        value = tracking ? new Constructor(buffer, offset) : new Constructor(buffer, offset, length / size);
      }
    } catch (error) {
      if (error === FAIL) throw error;
      fail();
    }
    this.#ids.set(id, value);
    return value;
  }

  #readError() {
    const id = this.#nextId++;
    let name = 'Error';
    let message;
    let stack;
    let cause;
    let hasCause = false;
    for (;;) {
      const tag = this.#varint();
      if (tag === E.end) break;
      if (errorByTag[tag] !== undefined) {
        name = errorByTag[tag];
      } else if (tag === E.message) {
        message = this.#readString();
      } else if (tag === E.stack) {
        stack = this.#readString();
      } else if (tag === E.cause) {
        cause = this.#readObject();
        hasCause = true;
      } else {
        fail();
      }
    }
    const Constructor = globalThis[name];
    const error = hasCause ? new Constructor(message, { cause }) : new Constructor(message);
    if (stack !== undefined) {
      Object.defineProperty(error, 'stack', { __proto__: null, value: stack, writable: true, enumerable: false, configurable: true });
    }
    this.#ids.set(id, error);
    return error;
  }
}

return { Serializer, Deserializer };
"##;

/// Defines the `Serializer` and `Deserializer` classes on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let factory = scope.compile_function(
        &["classOf"],
        SERDES_SOURCE,
        &ScriptOptions::new("node:internal/nurt/serdes").strict(),
    )?;
    let class_of = scope.function_from(
        "classOf",
        1,
        |scope: &mut dyn Scope, call: &CallInfo<'_>| {
            let value = call.arg(scope, 0);
            let class = scope.object_class(value);
            scope.string(class_name(class))
        },
    )?;
    let receiver = scope.undefined();
    let classes = scope.call(factory, receiver, &[class_of])?;
    let serializer = scope.get_named(classes, "Serializer")?;
    let deserializer = scope.get_named(classes, "Deserializer")?;
    scope.set_named(exports, "Serializer", serializer)?;
    scope.set_named(exports, "Deserializer", deserializer)?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
