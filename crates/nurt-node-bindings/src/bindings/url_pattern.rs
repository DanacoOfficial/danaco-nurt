// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/url_pattern.rs
// Responsibility:   The internalBinding('url_pattern') binding: the URLPattern class of the WHATWG URL Pattern Standard.
// Dependencies:     nurt_js, url, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `url_pattern` binding.
//!
//! `lib/internal/url.js` reads the class `URLPattern` of the binding and
//! exposes it as the global `URLPattern`. The class follows the URL Pattern
//! Standard (the standard that Node implements with `ada::url_pattern`) and is
//! written in JavaScript (see [`URL_PATTERN_SOURCE`]):
//!
//! * the constructor accepts a pattern string with an optional base URL, or a
//!   `URLPatternInit` object, and the option `ignoreCase`;
//! * a constructor string is split into components by the state machine of the
//!   standard, and every component is parsed as a pattern string (names,
//!   regular expression groups, wildcards, modifiers, prefixes and suffixes)
//!   and compiled to a `RegExp` with the flag `u`, or with the flag `v` when
//!   the expression uses set notation (the engine accepts `v` only partly:
//!   it rejects a plain `-` outside a class);
//! * `test` and `exec` parse the input as a URL (or process an init object),
//!   and match every component; `exec` returns the inputs and, for every
//!   component, the matched input and the groups;
//! * `protocol`, `username`, `password`, `hostname`, `port`, `pathname`,
//!   `search`, `hash` and `hasRegExpGroups` are the normalized pattern strings.
//!
//! The URL parser is the crate `url`, as in the `url` binding. Two native
//! functions reach it: `parseUrl(input, base)` returns the eight components of
//! a URL (and whether its path is opaque) or `undefined`, and
//! `canonicalize(kind, value, scheme)` applies the encoding step of one
//! component to a pattern fragment or an input value, or returns `null` when
//! the URL parser refuses it. A pattern that does not parse, a regular
//! expression that does not compile and a refused value throw a `TypeError`
//! with the code `ERR_INVALID_URL_PATTERN`.

use ::url::Url;
use ::url::quirks;
use nurt_js::{
    CallInfo, ErrorKind, JsResult, Scope, ScopeExt, ScriptOptions, Value, ValueKind,
};

use crate::environment::Environment;
use crate::errors;

/// The kinds that `canonicalize` accepts, in the order of the JavaScript side.
const KIND_PROTOCOL: u32 = 0;
const KIND_USERNAME: u32 = 1;
const KIND_PASSWORD: u32 = 2;
const KIND_HOSTNAME: u32 = 3;
const KIND_PORT: u32 = 4;
const KIND_PATHNAME: u32 = 5;
const KIND_OPAQUE_PATHNAME: u32 = 6;
const KIND_SEARCH: u32 = 7;
const KIND_HASH: u32 = 8;

/// The URL that the standard uses to canonicalize the components.
const DUMMY_URL: &str = "https://dummy.test";

/// The class `URLPattern`. It is the body of a function with the parameter
/// `host` (the object with `parseUrl`, `canonicalize` and `fail`) that returns
/// the exports of the binding.
pub const URL_PATTERN_SOURCE: &str = r##"
'use strict';
const COMPONENTS = ['protocol', 'username', 'password', 'hostname', 'port', 'pathname', 'search', 'hash'];
const INIT_KEYS = ['baseURL', 'hash', 'hostname', 'password', 'pathname', 'port', 'protocol', 'search', 'username'];
const SPECIAL_PORTS = { __proto__: null, ftp: '21', file: '', http: '80', https: '443', ws: '80', wss: '443' };
const SPECIAL_SCHEMES = ['ftp', 'file', 'http', 'https', 'ws', 'wss'];
const FULL_WILDCARD = '.*';
const regExpExec = RegExp.prototype.exec;
const regExpTest = RegExp.prototype.test;

const isSpecialScheme = (scheme) => scheme in SPECIAL_PORTS;
const includes = (list, value) => list.indexOf(value) !== -1;
const isDigit = (char) => char !== undefined && char >= '0' && char <= '9';
const ID_START = /^[\p{ID_Start}$_]$/u;
const ID_CONTINUE = /^[\p{ID_Continue}$\u200C\u200D]$/u;
const isValidNameCodePoint = (char, first) =>
  char !== undefined && (first ? ID_START : ID_CONTINUE).test(char);
const invalid = () => new TypeError('Invalid URL pattern');

const tokenize = (input, policy) => {
  const chars = Array.from(input);
  const tokens = [];
  let index = 0;
  let nextIndex = 0;
  let char;
  const seek = (position) => {
    nextIndex = position;
    char = chars[position];
    nextIndex++;
  };
  const add = (type, nextPosition, valuePosition, valueLength) => {
    tokens.push({ type, index, value: chars.slice(valuePosition, valuePosition + valueLength).join('') });
    index = nextPosition;
  };
  const addDefault = (type) => add(type, nextIndex, index, nextIndex - index);
  const fail = (nextPosition, valuePosition) => {
    if (policy === 'strict') throw invalid();
    add('invalid-char', nextPosition, valuePosition, nextPosition - valuePosition);
  };
  while (index < chars.length) {
    seek(index);
    if (char === '*') {
      addDefault('asterisk');
    } else if (char === '+' || char === '?') {
      addDefault('other-modifier');
    } else if (char === '\\') {
      if (index === chars.length - 1) {
        fail(nextIndex, index);
      } else {
        const escaped = nextIndex;
        seek(nextIndex);
        add('escaped-char', nextIndex, escaped, nextIndex - escaped);
      }
    } else if (char === '{') {
      addDefault('open');
    } else if (char === '}') {
      addDefault('close');
    } else if (char === ':') {
      let position = nextIndex;
      const start = position;
      while (position < chars.length) {
        seek(position);
        if (!isValidNameCodePoint(char, position === start)) break;
        position = nextIndex;
      }
      if (position <= start) fail(start, index);
      else add('name', position, start, position - start);
    } else if (char === '(') {
      let depth = 1;
      let position = nextIndex;
      const start = position;
      let error = false;
      while (position < chars.length) {
        seek(position);
        if (char.codePointAt(0) > 0x7f) {
          fail(start, index);
          error = true;
          break;
        }
        if (position === start && char === '?') {
          fail(start, index);
          error = true;
          break;
        }
        if (char === '\\') {
          if (position === chars.length - 1) {
            fail(start, index);
            error = true;
            break;
          }
          seek(nextIndex);
          if (char.codePointAt(0) > 0x7f) {
            fail(start, index);
            error = true;
            break;
          }
          position = nextIndex;
          continue;
        }
        if (char === ')') {
          depth--;
          if (depth === 0) {
            position = nextIndex;
            break;
          }
        } else if (char === '(') {
          depth++;
          if (position === chars.length - 1) {
            fail(start, index);
            error = true;
            break;
          }
          const temporary = nextIndex;
          seek(temporary);
          if (char !== '?') {
            fail(start, index);
            error = true;
            break;
          }
          seek(position);
        }
        position = nextIndex;
      }
      if (error) continue;
      if (depth !== 0) {
        fail(start, index);
        continue;
      }
      const length = position - start - 1;
      if (length === 0) {
        fail(start, index);
        continue;
      }
      add('regexp', position, start, length);
    } else {
      addDefault('char');
    }
  }
  tokens.push({ type: 'end', index, value: '' });
  return { tokens, chars };
};

const escapeRegExp = (text) => text.replace(/[.+*?^${}()[\]|/\\]/g, '\\$&');
const escapePattern = (text) => text.replace(/[+*?:{}()\\]/g, '\\$&');
const modifierString = (modifier) => {
  if (modifier === 'optional') return '?';
  if (modifier === 'zero-or-more') return '*';
  if (modifier === 'one-or-more') return '+';
  return '';
};
const segmentWildcard = (options) => `[^${escapeRegExp(options.delimiter)}]+?`;

const parsePattern = (input, options, encode) => {
  const { tokens } = tokenize(input, 'strict');
  const segment = segmentWildcard(options);
  const parts = [];
  let pending = '';
  let index = 0;
  let nextNumeric = 0;
  const consume = (type) => {
    const token = tokens[index];
    if (token.type !== type) return null;
    index++;
    return token;
  };
  const consumeRequired = (type) => {
    const token = consume(type);
    if (token === null) throw invalid();
    return token;
  };
  const consumeModifier = () => consume('other-modifier') ?? consume('asterisk');
  const consumeRegExpOrWildcard = (nameToken) => {
    let token = consume('regexp');
    if (nameToken === null && token === null) token = consume('asterisk');
    return token;
  };
  const consumeText = () => {
    let result = '';
    for (;;) {
      const token = consume('char') ?? consume('escaped-char');
      if (token === null) return result;
      result += token.value;
    }
  };
  const flush = () => {
    if (pending === '') return;
    const value = encode(pending);
    pending = '';
    parts.push({ type: 'fixed-text', value, modifier: 'none', name: '', prefix: '', suffix: '' });
  };
  const addPart = (prefix, nameToken, wildcardToken, suffix, modifierToken) => {
    let modifier = 'none';
    if (modifierToken !== null) {
      if (modifierToken.value === '?') modifier = 'optional';
      else if (modifierToken.value === '*') modifier = 'zero-or-more';
      else if (modifierToken.value === '+') modifier = 'one-or-more';
    }
    if (nameToken === null && wildcardToken === null && modifier === 'none') {
      pending += prefix;
      return;
    }
    flush();
    if (nameToken === null && wildcardToken === null) {
      if (prefix === '') return;
      parts.push({ type: 'fixed-text', value: encode(prefix), modifier, name: '', prefix: '', suffix: '' });
      return;
    }
    let regexp = segment;
    if (wildcardToken !== null) regexp = wildcardToken.type === 'asterisk' ? FULL_WILDCARD : wildcardToken.value;
    let type = 'regexp';
    if (regexp === segment) {
      type = 'segment-wildcard';
      regexp = '';
    } else if (regexp === FULL_WILDCARD) {
      type = 'full-wildcard';
      regexp = '';
    }
    let name = '';
    if (nameToken !== null) name = nameToken.value;
    else if (wildcardToken !== null) name = String(nextNumeric++);
    if (parts.some((part) => part.name === name)) throw invalid();
    parts.push({ type, value: regexp, modifier, name, prefix: encode(prefix), suffix: encode(suffix) });
  };
  while (index < tokens.length) {
    const charToken = consume('char');
    const nameToken = consume('name');
    const wildcardToken = consumeRegExpOrWildcard(nameToken);
    if (nameToken !== null || wildcardToken !== null) {
      let prefix = charToken === null ? '' : charToken.value;
      if (prefix !== '' && prefix !== options.prefix) {
        pending += prefix;
        prefix = '';
      }
      flush();
      addPart(prefix, nameToken, wildcardToken, '', consumeModifier());
      continue;
    }
    const fixed = charToken ?? consume('escaped-char');
    if (fixed !== null) {
      pending += fixed.value;
      continue;
    }
    if (consume('open') !== null) {
      const prefix = consumeText();
      const innerName = consume('name');
      const innerWildcard = consumeRegExpOrWildcard(innerName);
      const suffix = consumeText();
      consumeRequired('close');
      addPart(prefix, innerName, innerWildcard, suffix, consumeModifier());
      continue;
    }
    flush();
    consumeRequired('end');
  }
  return parts;
};

const generateRegExp = (parts, options) => {
  let result = '^';
  const names = [];
  for (const part of parts) {
    const modifier = modifierString(part.modifier);
    if (part.type === 'fixed-text') {
      if (part.modifier === 'none') result += escapeRegExp(part.value);
      else result += `(?:${escapeRegExp(part.value)})${modifier}`;
      continue;
    }
    names.push(part.name);
    let regexp = part.value;
    if (part.type === 'segment-wildcard') regexp = segmentWildcard(options);
    else if (part.type === 'full-wildcard') regexp = FULL_WILDCARD;
    const prefix = escapeRegExp(part.prefix);
    const suffix = escapeRegExp(part.suffix);
    if (part.prefix === '' && part.suffix === '') {
      if (part.modifier === 'none' || part.modifier === 'optional') result += `(${regexp})${modifier}`;
      else result += `((?:${regexp})${modifier})`;
      continue;
    }
    if (part.modifier === 'none' || part.modifier === 'optional') {
      result += `(?:${prefix}(${regexp})${suffix})${modifier}`;
      continue;
    }
    result += `(?:${prefix}((?:${regexp})(?:${suffix}${prefix}(?:${regexp}))*)${suffix})`;
    if (part.modifier === 'zero-or-more') result += '?';
  }
  return { source: `${result}$`, names };
};

const generatePattern = (parts, options) => {
  let result = '';
  for (let index = 0; index < parts.length; index++) {
    const part = parts[index];
    const previous = index > 0 ? parts[index - 1] : null;
    const next = index < parts.length - 1 ? parts[index + 1] : null;
    if (part.type === 'fixed-text') {
      if (part.modifier === 'none') result += escapePattern(part.value);
      else result += `{${escapePattern(part.value)}}${modifierString(part.modifier)}`;
      continue;
    }
    const customName = !isDigit(part.name[0]);
    let needsGrouping = part.suffix !== '' || (part.prefix !== '' && part.prefix !== options.prefix);
    if (!needsGrouping && customName && part.type === 'segment-wildcard' && part.modifier === 'none' &&
        next !== null && next.prefix === '' && next.suffix === '') {
      if (next.type === 'fixed-text') needsGrouping = isValidNameCodePoint(Array.from(next.value)[0], false);
      else needsGrouping = isDigit(next.name[0]);
    }
    if (!needsGrouping && part.prefix === '' && previous !== null && previous.type === 'fixed-text') {
      const last = Array.from(previous.value).pop();
      if (last === options.prefix && options.prefix !== '') needsGrouping = true;
    }
    if (needsGrouping) result += '{';
    result += escapePattern(part.prefix);
    if (customName) result += `:${part.name}`;
    if (part.type === 'regexp') {
      result += `(${part.value})`;
    } else if (part.type === 'segment-wildcard') {
      if (!customName) result += `(${segmentWildcard(options)})`;
    } else if (!customName && (previous === null || previous.type === 'fixed-text' ||
               previous.modifier !== 'none' || needsGrouping || part.prefix !== '')) {
      result += '*';
    } else {
      result += `(${FULL_WILDCARD})`;
    }
    if (part.type === 'segment-wildcard' && customName && part.suffix !== '' &&
        isValidNameCodePoint(Array.from(part.suffix)[0], false)) {
      result += '\\';
    }
    result += escapePattern(part.suffix);
    if (needsGrouping) result += '}';
    result += modifierString(part.modifier);
  }
  return result;
};

// The standard compiles the expression with the flag `v`. The engine accepts `v` only for expressions that use
// set notation (it rejects a plain `-` outside a class), so `u` is tried first and `v` is the fallback.
const makeRegExp = (source, ignoreCase) => {
  const suffix = ignoreCase ? 'i' : '';
  try {
    return new RegExp(source, `u${suffix}`);
  } catch {
    return new RegExp(source, `v${suffix}`);
  }
};

const compile = (input, encode, options) => {
  const parts = parsePattern(input, options, encode);
  const { source, names } = generateRegExp(parts, options);
  const regexp = makeRegExp(source, options.ignoreCase);
  return {
    pattern: generatePattern(parts, options),
    regexp,
    names,
    hasRegExpGroups: parts.some((part) => part.type === 'regexp'),
  };
};

const canonicalize = (kind, value, scheme) => {
  const result = host.canonicalize(kind, value, scheme);
  if (result === null) throw invalid();
  return result;
};
const encodeProtocol = (value) => (value === '' ? '' : canonicalize(0, value));
const encodeUsername = (value) => (value === '' ? '' : canonicalize(1, value));
const encodePassword = (value) => (value === '' ? '' : canonicalize(2, value));
const encodeHostname = (value) => (value === '' ? '' : canonicalize(3, value));
const encodeIPv6Hostname = (value) => {
  let result = '';
  for (const char of value) {
    if (!/^[\[\]:0-9a-fA-F]$/.test(char)) throw invalid();
    result += char.toLowerCase();
  }
  return result;
};
const encodePortWith = (scheme) => (value) => (value === '' ? '' : canonicalize(4, value, scheme));
const encodePathname = (value) => (value === '' ? '' : canonicalize(5, value));
const encodeOpaquePathname = (value) => (value === '' ? '' : canonicalize(6, value));
const encodeSearch = (value) => (value === '' ? '' : canonicalize(7, value));
const encodeHash = (value) => (value === '' ? '' : canonicalize(8, value));

const isAbsolutePathname = (input, type) => {
  if (input === '') return false;
  if (input[0] === '/') return true;
  if (type === 'url') return false;
  if (input.length < 2) return false;
  return (input[0] === '\\' || input[0] === '{') && input[1] === '/';
};

const processInit = (init, type, seed) => {
  const result = { ...seed };
  let base = null;
  if (init.baseURL !== undefined) {
    base = host.parseUrl(init.baseURL);
    if (base === undefined) throw invalid();
    const has = (...keys) => keys.some((key) => init[key] !== undefined);
    const escape = type === 'pattern' ? escapePattern : (text) => text;
    if (init.protocol === undefined) result.protocol = escape(base[0]);
    if (type !== 'pattern' && !has('protocol', 'hostname', 'port', 'username')) result.username = escape(base[1]);
    if (type !== 'pattern' && !has('protocol', 'hostname', 'port', 'username', 'password')) {
      result.password = escape(base[2]);
    }
    if (!has('protocol', 'hostname')) result.hostname = escape(base[3]);
    if (!has('protocol', 'hostname', 'port')) result.port = escape(base[4]);
    if (!has('protocol', 'hostname', 'port', 'pathname')) result.pathname = escape(base[5]);
    if (!has('protocol', 'hostname', 'port', 'pathname', 'search')) result.search = escape(base[6]);
    if (!has('protocol', 'hostname', 'port', 'pathname', 'search', 'hash')) result.hash = escape(base[7]);
  }
  if (init.protocol !== undefined) {
    const stripped = init.protocol.endsWith(':') ? init.protocol.slice(0, -1) : init.protocol;
    result.protocol = type === 'pattern' ? stripped : encodeProtocol(stripped);
  }
  if (init.username !== undefined) result.username = type === 'pattern' ? init.username : encodeUsername(init.username);
  if (init.password !== undefined) result.password = type === 'pattern' ? init.password : encodePassword(init.password);
  if (init.hostname !== undefined) result.hostname = type === 'pattern' ? init.hostname : encodeHostname(init.hostname);
  if (init.port !== undefined) {
    result.port = type === 'pattern' ? init.port : encodePortWith(result.protocol)(init.port);
  }
  if (init.pathname !== undefined) {
    let pathname = init.pathname;
    if (base !== null && !base[8] && !isAbsolutePathname(pathname, type)) {
      const slash = base[5].lastIndexOf('/');
      if (slash !== -1) pathname = base[5].slice(0, slash + 1) + pathname;
    }
    if (type === 'pattern') result.pathname = pathname;
    else if (result.protocol === '' || isSpecialScheme(result.protocol)) result.pathname = encodePathname(pathname);
    else result.pathname = encodeOpaquePathname(pathname);
  }
  if (init.search !== undefined) {
    const stripped = init.search[0] === '?' ? init.search.slice(1) : init.search;
    result.search = type === 'pattern' ? stripped : encodeSearch(stripped);
  }
  if (init.hash !== undefined) {
    const stripped = init.hash[0] === '#' ? init.hash.slice(1) : init.hash;
    result.hash = type === 'pattern' ? stripped : encodeHash(stripped);
  }
  return result;
};

const DEFAULT_OPTIONS = { delimiter: '', prefix: '' };
const HOSTNAME_OPTIONS = { delimiter: '.', prefix: '' };
const PATHNAME_OPTIONS = { delimiter: '/', prefix: '/' };

const matchesSpecialScheme = (component) =>
  SPECIAL_SCHEMES.some((scheme) => Reflect.apply(regExpTest, component.regexp, [scheme]));

const parseConstructorString = (input) => {
  const { tokens, chars } = tokenize(input, 'lenient');
  const result = {};
  let componentStart = 0;
  let tokenIndex = 0;
  let tokenIncrement = 1;
  let groupDepth = 0;
  let ipv6Depth = 0;
  let specialFlag = false;
  let state = 'init';
  const safe = (position) => (position < tokens.length ? tokens[position] : tokens[tokens.length - 1]);
  const nonSpecial = (position, value) => {
    const token = safe(position);
    return token.value === value && (token.type === 'char' || token.type === 'escaped-char' || token.type === 'invalid-char');
  };
  const componentString = () => chars.slice(safe(componentStart).index, safe(tokenIndex).index).join('');
  const changeState = (next, skip) => {
    if (state !== 'init' && state !== 'authority' && state !== 'done') result[state] = componentString();
    if (state !== 'init' && next !== 'done') {
      if (includes(['protocol', 'authority', 'username', 'password'], state) &&
          includes(['port', 'pathname', 'search', 'hash'], next) && result.hostname === undefined) {
        result.hostname = '';
      }
      if (includes(['protocol', 'authority', 'username', 'password', 'hostname', 'port'], state) &&
          includes(['search', 'hash'], next) && result.pathname === undefined) {
        result.pathname = specialFlag ? '/' : '';
      }
      if (includes(['protocol', 'authority', 'username', 'password', 'hostname', 'port', 'pathname'], state) &&
          next === 'hash' && result.search === undefined) {
        result.search = '';
      }
    }
    state = next;
    tokenIndex += skip;
    componentStart = tokenIndex;
    tokenIncrement = 0;
  };
  const rewind = () => {
    tokenIndex = componentStart;
    tokenIncrement = 0;
  };
  const isSearchPrefix = () => {
    if (nonSpecial(tokenIndex, '?')) return true;
    if (tokens[tokenIndex].value !== '?') return false;
    if (tokenIndex - 1 < 0) return true;
    const previous = safe(tokenIndex - 1);
    return !includes(['name', 'regexp', 'close', 'asterisk'], previous.type);
  };
  const isHashPrefix = () => nonSpecial(tokenIndex, '#');
  const isPathnameStart = () => nonSpecial(tokenIndex, '/');
  while (tokenIndex < tokens.length) {
    tokenIncrement = 1;
    if (tokens[tokenIndex].type === 'end') {
      if (state === 'init') {
        rewind();
        if (isHashPrefix()) changeState('hash', 1);
        else if (isSearchPrefix()) changeState('search', 1);
        else changeState('pathname', 0);
        tokenIndex += tokenIncrement;
        continue;
      }
      if (state === 'authority') {
        rewind();
        state = 'hostname';
        tokenIndex += tokenIncrement;
        continue;
      }
      changeState('done', 0);
      break;
    }
    const type = tokens[tokenIndex].type;
    if (type === 'open') {
      groupDepth++;
      tokenIndex += tokenIncrement;
      continue;
    }
    if (groupDepth > 0) {
      if (type === 'close') {
        groupDepth--;
      } else {
        tokenIndex += tokenIncrement;
        continue;
      }
    }
    switch (state) {
      case 'init':
        if (nonSpecial(tokenIndex, ':')) {
          rewind();
          state = 'protocol';
        }
        break;
      case 'protocol':
        if (nonSpecial(tokenIndex, ':')) {
          const protocol = compile(componentString(), encodeProtocol, DEFAULT_OPTIONS);
          specialFlag = matchesSpecialScheme(protocol);
          let next = 'pathname';
          let skip = 1;
          if (nonSpecial(tokenIndex + 1, '/') && nonSpecial(tokenIndex + 2, '/')) {
            next = 'authority';
            skip = 3;
          } else if (specialFlag) {
            next = 'authority';
          }
          changeState(next, skip);
        }
        break;
      case 'authority':
        if (nonSpecial(tokenIndex, '@')) {
          rewind();
          state = 'username';
        } else if (isPathnameStart() || isSearchPrefix() || isHashPrefix()) {
          rewind();
          state = 'hostname';
        }
        break;
      case 'username':
        if (nonSpecial(tokenIndex, ':')) changeState('password', 1);
        else if (nonSpecial(tokenIndex, '@')) changeState('hostname', 1);
        break;
      case 'password':
        if (nonSpecial(tokenIndex, '@')) changeState('hostname', 1);
        break;
      case 'hostname':
        if (nonSpecial(tokenIndex, '[')) ipv6Depth++;
        else if (nonSpecial(tokenIndex, ']')) ipv6Depth--;
        else if (nonSpecial(tokenIndex, ':') && ipv6Depth === 0) changeState('port', 1);
        else if (isPathnameStart()) changeState('pathname', 0);
        else if (isSearchPrefix()) changeState('search', 1);
        else if (isHashPrefix()) changeState('hash', 1);
        break;
      case 'port':
        if (isPathnameStart()) changeState('pathname', 0);
        else if (isSearchPrefix()) changeState('search', 1);
        else if (isHashPrefix()) changeState('hash', 1);
        break;
      case 'pathname':
        if (isSearchPrefix()) changeState('search', 1);
        else if (isHashPrefix()) changeState('hash', 1);
        break;
      case 'search':
        if (isHashPrefix()) changeState('hash', 1);
        break;
      default:
        break;
    }
    tokenIndex += tokenIncrement;
  }
  if (result.hostname !== undefined && result.port === undefined) result.port = '';
  return result;
};

const toUSVString = (value) => {
  const text = String(value);
  return typeof text.toWellFormed === 'function' ? text.toWellFormed() : text;
};

const toInit = (input) => {
  const init = {};
  for (const key of INIT_KEYS) {
    const value = input[key];
    if (value !== undefined) init[key] = toUSVString(value);
  }
  return init;
};

const toInput = (input) => {
  if (input === undefined || input === null) return {};
  if (typeof input === 'object' || typeof input === 'function') return toInit(input);
  return toUSVString(input);
};

const isIPv6Pattern = (input) => {
  if (input.length < 2) return false;
  if (input[0] === '[') return true;
  return (input[0] === '{' || input[0] === '\\') && input[1] === '[';
};

class URLPattern {
  #components;
  #hasRegExpGroups;

  constructor(input = undefined, baseURLOrOptions = undefined, maybeOptions = undefined) {
    let baseURL = null;
    let options = baseURLOrOptions;
    if (baseURLOrOptions !== undefined && baseURLOrOptions !== null &&
        typeof baseURLOrOptions !== 'object' && typeof baseURLOrOptions !== 'function') {
      baseURL = toUSVString(baseURLOrOptions);
      options = maybeOptions;
    }
    const converted = toInput(input);
    const ignoreCase = options !== undefined && options !== null && Boolean(options.ignoreCase);
    try {
      let init = converted;
      if (typeof converted === 'string') {
        init = parseConstructorString(converted);
        if (baseURL === null && init.protocol === undefined) throw invalid();
        if (baseURL !== null) init.baseURL = baseURL;
      } else if (baseURL !== null) {
        throw invalid();
      }
      const processed = processInit(init, 'pattern', {});
      for (const name of COMPONENTS) {
        if (processed[name] === undefined) processed[name] = '*';
      }
      if (isSpecialScheme(processed.protocol) && processed.port === SPECIAL_PORTS[processed.protocol]) {
        processed.port = '';
      }
      const plain = { delimiter: '', prefix: '', ignoreCase };
      const hostnameOptions = { delimiter: '.', prefix: '', ignoreCase };
      const pathnameOptions = { delimiter: '/', prefix: '/', ignoreCase };
      const components = {};
      components.protocol = compile(processed.protocol, encodeProtocol, plain);
      components.username = compile(processed.username, encodeUsername, plain);
      components.password = compile(processed.password, encodePassword, plain);
      components.hostname = compile(
        processed.hostname, isIPv6Pattern(processed.hostname) ? encodeIPv6Hostname : encodeHostname, hostnameOptions);
      components.port = compile(processed.port, encodePortWith(null), plain);
      components.pathname = matchesSpecialScheme(components.protocol) ?
        compile(processed.pathname, encodePathname, pathnameOptions) :
        compile(processed.pathname, encodeOpaquePathname, plain);
      components.search = compile(processed.search, encodeSearch, plain);
      components.hash = compile(processed.hash, encodeHash, plain);
      this.#components = components;
      this.#hasRegExpGroups = COMPONENTS.some((name) => components[name].hasRegExpGroups);
    } catch {
      host.fail(0);
    }
  }

  #match(input, baseURLInput, operation) {
    const converted = toInput(input);
    const baseURL = baseURLInput === undefined ? null : toUSVString(baseURLInput);
    const inputs = [];
    let values;
    if (typeof converted === 'string') {
      inputs.push(converted);
      if (baseURL !== null) {
        if (host.parseUrl(baseURL) === undefined) return null;
        inputs.push(baseURL);
      }
      const parsed = host.parseUrl(converted, baseURL === null ? undefined : baseURL);
      if (parsed === undefined) return null;
      values = parsed;
    } else {
      if (baseURL !== null) host.fail(operation);
      inputs.push(converted);
      let processed;
      try {
        processed = processInit(converted, 'url',
          { protocol: '', username: '', password: '', hostname: '', port: '', pathname: '', search: '', hash: '' });
      } catch {
        return null;
      }
      values = COMPONENTS.map((name) => processed[name]);
    }
    const parts = {};
    for (let index = 0; index < COMPONENTS.length; index++) {
      const name = COMPONENTS[index];
      const component = this.#components[name];
      const matched = Reflect.apply(regExpExec, component.regexp, [values[index]]);
      if (matched === null) return null;
      const groups = {};
      for (let group = 0; group < component.names.length; group++) groups[component.names[group]] = matched[group + 1];
      parts[name] = { groups, input: values[index] };
    }
    return {
      hash: parts.hash,
      hostname: parts.hostname,
      inputs,
      password: parts.password,
      pathname: parts.pathname,
      port: parts.port,
      protocol: parts.protocol,
      search: parts.search,
      username: parts.username,
    };
  }

  test(input = undefined, baseURL = undefined) {
    return this.#match(input, baseURL, 2) !== null;
  }

  exec(input = undefined, baseURL = undefined) {
    return this.#match(input, baseURL, 1);
  }

  get protocol() { return this.#components.protocol.pattern; }
  get username() { return this.#components.username.pattern; }
  get password() { return this.#components.password.pattern; }
  get hostname() { return this.#components.hostname.pattern; }
  get port() { return this.#components.port.pattern; }
  get pathname() { return this.#components.pathname.pattern; }
  get search() { return this.#components.search.pattern; }
  get hash() { return this.#components.hash.pattern; }
  get hasRegExpGroups() { return this.#hasRegExpGroups; }
}

return { URLPattern };
"##;

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let host = scope.new_object()?;
    scope.set_method(host, "parseUrl", 2, parse_url)?;
    scope.set_method(host, "canonicalize", 3, canonicalize)?;
    scope.set_method(host, "fail", 1, fail)?;
    let factory = scope.compile_function(
        &["host"],
        URL_PATTERN_SOURCE,
        &ScriptOptions::new("node:internal/nurt/url_pattern").strict(),
    )?;
    let receiver = scope.undefined();
    let members = scope.call(factory, receiver, &[host])?;
    let class = scope.get_named(members, "URLPattern")?;
    scope.set_named(exports, "URLPattern", class)
}

/// Parses `input` against the optional `base` as the URL constructor does.
fn parse_with_base(input: &str, base: Option<&str>) -> Option<Url> {
    match base {
        None => Url::parse(input).ok(),
        Some(base) => Url::parse(base).ok()?.join(input).ok(),
    }
}

/// Returns the string held by the value, or none when the value is not a string.
fn optional_string(scope: &mut dyn Scope, value: Value) -> JsResult<Option<String>> {
    match scope.kind(value) {
        ValueKind::Undefined | ValueKind::Null => Ok(None),
        _ => scope.to_rust_string(value).map(Some),
    }
}

/// `parseUrl(input, base)`: the components of the URL as an array of nine
/// entries (`protocol` without the colon, `username`, `password`, `hostname`,
/// `port`, `pathname`, `search` without the question mark, `hash` without the
/// number sign, and whether the path is opaque), or `undefined`.
fn parse_url(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let input = call.arg(scope, 0);
    let input = scope.to_rust_string(input)?;
    let base = call.arg(scope, 1);
    let base = optional_string(scope, base)?;
    let Some(url) = parse_with_base(&input, base.as_deref()) else {
        return Ok(scope.undefined());
    };
    let protocol = quirks::protocol(&url).trim_end_matches(':').to_owned();
    let search = quirks::search(&url).strip_prefix('?').unwrap_or_default().to_owned();
    let hash = quirks::hash(&url).strip_prefix('#').unwrap_or_default().to_owned();
    let texts = [
        protocol,
        quirks::username(&url).to_owned(),
        quirks::password(&url).to_owned(),
        quirks::hostname(&url).to_owned(),
        quirks::port(&url).to_owned(),
        quirks::pathname(&url).to_owned(),
        search,
        hash,
    ];
    let mut items = Vec::with_capacity(9);
    for text in &texts {
        items.push(scope.string(text)?);
    }
    items.push(scope.boolean(url.cannot_be_a_base()));
    scope.new_array_from(&items)
}

/// The default port of a special scheme, `None` for other schemes.
fn default_port(scheme: &str) -> Option<u16> {
    match scheme {
        "http" | "ws" => Some(80),
        "https" | "wss" => Some(443),
        "ftp" => Some(21),
        _ => None,
    }
}

/// The URL of the standard that canonicalizations are applied to.
fn dummy() -> Option<Url> {
    Url::parse(DUMMY_URL).ok()
}

/// Percent-encodes the characters that the opaque path state encodes (the C0
/// control percent-encode set).
fn encode_opaque_path(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if ch.is_ascii() && !ch.is_ascii_control() {
            out.push(ch);
        } else {
            let mut buffer = [0_u8; 4];
            for byte in ch.encode_utf8(&mut buffer).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}

/// The port that the port state with an override stores for `value` under
/// `scheme`: the leading digits, empty when they are the default port.
fn canonical_port(value: &str, scheme: Option<&str>) -> Option<String> {
    let cleaned: String = value.chars().filter(|ch| !matches!(ch, '\t' | '\n' | '\r')).collect();
    let digits: String = cleaned.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    let number: u32 = digits.parse().ok()?;
    if number > 65535 {
        return None;
    }
    let number = num_traits::AsPrimitive::<u16>::as_(number);
    if scheme.and_then(default_port) == Some(number) {
        Some(String::new())
    } else {
        Some(number.to_string())
    }
}

/// `canonicalize(kind, value, scheme)`: the encoding step of one component, or
/// `null` when the URL parser refuses the value.
fn canonicalize(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let kind = call.arg(scope, 0);
    let kind = num_traits::AsPrimitive::<u32>::as_(scope.to_number(kind)?);
    let value = call.arg(scope, 1);
    let value = scope.to_rust_string(value)?;
    let scheme = call.arg(scope, 2);
    let scheme = optional_string(scope, scheme)?;
    let result = canonicalize_text(kind, &value, scheme.as_deref());
    match result {
        Some(text) => scope.string(&text),
        None => Ok(scope.null()),
    }
}

/// Canonicalizes the text of the given component kind for the optional scheme.
fn canonicalize_text(kind: u32, value: &str, scheme: Option<&str>) -> Option<String> {
    match kind {
        KIND_PROTOCOL => {
            let url = Url::parse(&format!("{value}://dummy.test")).ok()?;
            Some(url.scheme().to_owned())
        }
        KIND_USERNAME => {
            let mut url = dummy()?;
            quirks::set_username(&mut url, value).ok()?;
            Some(quirks::username(&url).to_owned())
        }
        KIND_PASSWORD => {
            let mut url = dummy()?;
            quirks::set_password(&mut url, value).ok()?;
            Some(quirks::password(&url).to_owned())
        }
        KIND_HOSTNAME => {
            let mut url = dummy()?;
            quirks::set_hostname(&mut url, value).ok()?;
            Some(quirks::hostname(&url).to_owned())
        }
        KIND_PORT => canonical_port(value, scheme),
        KIND_PATHNAME => {
            let leading_slash = value.starts_with('/');
            let modified = if leading_slash { value.to_owned() } else { format!("/-{value}") };
            let mut url = dummy()?;
            quirks::set_pathname(&mut url, &modified);
            let path = quirks::pathname(&url).to_owned();
            Some(if leading_slash { path } else { path.chars().skip(2).collect() })
        }
        KIND_OPAQUE_PATHNAME => Some(encode_opaque_path(value)),
        KIND_SEARCH => {
            let mut url = dummy()?;
            quirks::set_search(&mut url, value);
            Some(quirks::search(&url).strip_prefix('?').unwrap_or_default().to_owned())
        }
        KIND_HASH => {
            let mut url = dummy()?;
            quirks::set_hash(&mut url, value);
            Some(quirks::hash(&url).strip_prefix('#').unwrap_or_default().to_owned())
        }
        _ => None,
    }
}

/// `fail(operation)`: throws the `TypeError` of a failed construction (0), `exec` (1) or `test` (2).
fn fail(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let operation = call.arg(scope, 0);
    let operation = num_traits::AsPrimitive::<u32>::as_(scope.to_number(operation)?);
    let (code, message) = match operation {
        1 => ("ERR_OPERATION_FAILED", "Failed to exec URLPattern"),
        2 => ("ERR_OPERATION_FAILED", "Failed to test URLPattern"),
        _ => ("ERR_INVALID_URL_PATTERN", "Failed to construct URLPattern"),
    };
    Err(errors::node_error(ErrorKind::TypeError, code, message))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
