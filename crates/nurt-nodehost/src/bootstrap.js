// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/src/bootstrap.js
// Responsibility:   Process core, timers, console and event hooks that the host installs before the first script.
// Dependencies:     host object and internalBinding of the host
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

// The host evaluates this file as a function expression and calls it with
// (host, internalBinding, config). The function installs `process`, `console`,
// the timer functions and `queueMicrotask` on the global object and returns the
// object of the hooks that the host calls: beforeExit, exit, fatal,
// formatError, processRejection and print.

(function bootstrap(host, internalBinding, config) {
  'use strict';

  const timersBinding = internalBinding('timers');
  const pm = internalBinding('process_methods');
  const uv = internalBinding('uv');
  const global = globalThis;

  const ObjectDefineProperty = Object.defineProperty;
  const hide = (target, name, value) => {
    ObjectDefineProperty(target, name, { value, writable: true, configurable: true, enumerable: false });
    return value;
  };

  function makeError(Type, code, message) {
    const error = new Type(message);
    ObjectDefineProperty(error, 'code', { value: code, writable: true, configurable: true, enumerable: true });
    return error;
  }

  function describeReceived(value) {
    if (value === undefined || value === null) return String(value);
    if (typeof value === 'function') return `function ${value.name}`;
    if (typeof value === 'object') {
      const name = value.constructor && value.constructor.name;
      return name ? `an instance of ${name}` : inspect(value, { depth: -1 });
    }
    let shown = inspect(value);
    if (shown.length > 28) shown = `${shown.slice(0, 25)}...`;
    return `type ${typeof value} (${shown})`;
  }

  function invalidArgType(name, expected, value) {
    return makeError(TypeError, 'ERR_INVALID_ARG_TYPE',
      `The "${name}" argument must be ${expected}. Received ${describeReceived(value)}`);
  }

  // ------------------------------------------------------------------ inspect

  function quote(text) {
    const single = text.includes("'");
    const double = text.includes('"');
    let mark = "'";
    if (single) mark = double ? (text.includes('`') ? "'" : '`') : '"';
    const escaped = text.replace(/[\\\n\r\t\b\f\v\x00-\x1f]/g, (char) => {
      switch (char) {
        case '\\': return '\\\\';
        case '\n': return '\\n';
        case '\r': return '\\r';
        case '\t': return '\\t';
        case '\b': return '\\b';
        case '\f': return '\\f';
        case '\v': return '\\v';
        default: return `\\x${char.charCodeAt(0).toString(16).padStart(2, '0').toUpperCase()}`;
      }
    });
    return mark + (mark === "'" ? escaped.replace(/'/g, "\\'") : escaped) + mark;
  }

  const identifier = /^[A-Za-z_$][A-Za-z0-9_$]*$/;

  function formatKey(key) {
    if (typeof key === 'symbol') return `[${key.toString()}]`;
    return identifier.test(key) ? key : quote(key);
  }

  function reduceToSingleString(output, base, braces, compact, indentation) {
    const start = output.length + indentation + braces[0].length + base.length + 10;
    const total = output.reduce((sum, part) => sum + part.length + 2, start);
    const hasNewline = output.some((part) => part.includes('\n'));
    if (!hasNewline && total + output.length <= 72 && output.length <= compact * 4 + 6) {
      return `${base ? `${base} ` : ''}${braces[0]} ${output.join(', ')} ${braces[1]}`;
    }
    const pad = `\n${' '.repeat(indentation)}  `;
    return `${base ? `${base} ` : ''}${braces[0]}${pad}${output.join(`,${pad}`)}\n${' '.repeat(indentation)}${braces[1]}`;
  }

  function inspect(value, options) {
    const settings = Object.assign({ depth: 2, compact: 3 }, options);
    return formatValue(value, settings, 0, []);
  }

  function formatPrimitive(value) {
    switch (typeof value) {
      case 'string': return quote(value);
      case 'number': return Object.is(value, -0) ? '-0' : String(value);
      case 'bigint': return `${value}n`;
      case 'boolean': case 'undefined': return String(value);
      case 'symbol': return value.toString();
      default: return null;
    }
  }

  function formatValue(value, settings, depth, seen) {
    if (value === null) return 'null';
    const primitive = formatPrimitive(value);
    if (primitive !== null) return primitive;
    if (seen.includes(value)) return '[Circular *1]';
    if (typeof value === 'function') {
      const name = value.name;
      const source = Function.prototype.toString.call(value);
      const kind = source.startsWith('class') ? 'class' : 'Function';
      const base = kind === 'class' ? `[class ${name || '(anonymous)'}]` : `[Function: ${name || '(anonymous)'}]`;
      const keys = Object.keys(value);
      if (keys.length === 0) return base;
      return formatObjectBody(value, settings, depth, seen, base, ['{', '}'], keys);
    }
    if (value instanceof Error) {
      const stack = typeof value.stack === 'string' && value.stack.length > 0 ? value.stack : String(value);
      const keys = Object.keys(value).filter((key) => key !== 'stack' && key !== 'message');
      if (keys.length === 0) return stack;
      return formatObjectBody(value, settings, depth, seen, stack, ['{', '}'], keys);
    }
    if (value instanceof Date) return Number.isNaN(value.getTime()) ? 'Invalid Date' : value.toISOString();
    if (value instanceof RegExp) return RegExp.prototype.toString.call(value);
    if (depth > settings.depth) {
      return Array.isArray(value) ? '[Array]' : `[${(value.constructor && value.constructor.name) || 'Object'}]`;
    }
    seen.push(value);
    try {
      if (Array.isArray(value)) {
        const output = [];
        let holes = 0;
        for (let index = 0; index < value.length && output.length < 100; index++) {
          if (!(index in value)) { holes++; continue; }
          if (holes > 0) { output.push(`<${holes} empty item${holes > 1 ? 's' : ''}>`); holes = 0; }
          output.push(formatValue(value[index], settings, depth + 1, seen));
        }
        if (holes > 0) output.push(`<${holes} empty item${holes > 1 ? 's' : ''}>`);
        if (value.length > 100) output.push(`... ${value.length - 100} more item${value.length - 100 > 1 ? 's' : ''}`);
        for (const key of Object.keys(value)) {
          if (String(Number(key)) === key) continue;
          output.push(`${formatKey(key)}: ${formatValue(value[key], settings, depth + 1, seen)}`);
        }
        return reduceToSingleString(output, '', ['[', ']'], settings.compact, depth * 2);
      }
      if (ArrayBuffer.isView(value) && !(value instanceof DataView)) {
        const name = value.constructor.name;
        const output = Array.from(value, (item) => formatPrimitive(item));
        return reduceToSingleString(output, `${name}(${value.length})`, ['[', ']'], settings.compact, depth * 2);
      }
      if (value instanceof Map) {
        const output = [];
        for (const [key, entry] of value) {
          output.push(`${formatValue(key, settings, depth + 1, seen)} => ${formatValue(entry, settings, depth + 1, seen)}`);
        }
        return reduceToSingleString(output, `Map(${value.size})`, ['{', '}'], settings.compact, depth * 2);
      }
      if (value instanceof Set) {
        const output = [];
        for (const entry of value) output.push(formatValue(entry, settings, depth + 1, seen));
        return reduceToSingleString(output, `Set(${value.size})`, ['{', '}'], settings.compact, depth * 2);
      }
      if (value instanceof Promise) return 'Promise { <state unavailable> }';
      const keys = Reflect.ownKeys(value).filter((key) => Object.prototype.propertyIsEnumerable.call(value, key));
      const constructor = Object.getPrototypeOf(value) === null
        ? '[Object: null prototype]'
        : (value.constructor && value.constructor.name !== 'Object' ? value.constructor.name : '');
      if (keys.length === 0) return constructor ? `${constructor} {}` : '{}';
      return formatObjectBody(value, settings, depth, seen, constructor, ['{', '}'], keys);
    } finally {
      seen.pop();
    }
  }

  function formatObjectBody(value, settings, depth, seen, base, braces, keys) {
    if (depth > settings.depth) return `[${(value.constructor && value.constructor.name) || 'Object'}]`;
    seen.push(value);
    try {
      const output = keys.map((key) => {
        const descriptor = Object.getOwnPropertyDescriptor(value, key);
        let shown;
        if (descriptor && (descriptor.get || descriptor.set)) {
          shown = descriptor.get ? (descriptor.set ? '[Getter/Setter]' : '[Getter]') : '[Setter]';
        } else {
          shown = formatValue(value[key], settings, depth + 1, seen);
        }
        return `${formatKey(key)}: ${shown}`;
      });
      return reduceToSingleString(output, base, braces, settings.compact, depth * 2);
    } finally {
      seen.pop();
    }
  }

  function format(...args) {
    let index = 0;
    let result = '';
    const first = args[0];
    if (typeof first === 'string') {
      index = 1;
      if (args.length === 1) return first;
      let last = 0;
      for (let position = 0; position < first.length - 1; position++) {
        if (first.charCodeAt(position) !== 37) continue;
        const next = first[position + 1];
        let replacement;
        switch (next) {
          case 's': {
            const arg = args[index];
            replacement = typeof arg === 'string' ? arg
              : (typeof arg === 'object' && arg !== null) || typeof arg === 'function' ? inspect(arg, { depth: 0 })
              : typeof arg === 'bigint' ? `${arg}n` : String(arg);
            break;
          }
          case 'd': {
            const arg = args[index];
            replacement = typeof arg === 'bigint' ? `${arg}n` : typeof arg === 'symbol' ? 'NaN' : formatNumber(Number(arg));
            break;
          }
          case 'i': {
            const arg = args[index];
            replacement = typeof arg === 'bigint' ? `${arg}n` : typeof arg === 'symbol' ? 'NaN' : formatNumber(parseInt(arg, 10));
            break;
          }
          case 'f': replacement = typeof args[index] === 'symbol' ? 'NaN' : formatNumber(parseFloat(args[index])); break;
          case 'j': {
            try { replacement = JSON.stringify(args[index]); } catch { replacement = '[Circular]'; }
            break;
          }
          case 'o': case 'O': replacement = inspect(args[index], { depth: next === 'o' ? 4 : 2 }); break;
          case 'c': replacement = ''; break;
          case '%': result += first.slice(last, position) + '%'; last = position + 2; position++; continue;
          default: continue;
        }
        if (index >= args.length) continue;
        index++;
        result += first.slice(last, position) + replacement;
        last = position + 2;
        position++;
      }
      result += first.slice(last);
    }
    for (; index < args.length; index++) {
      const arg = args[index];
      result += (index > 0 ? ' ' : '') + (typeof arg === 'string' ? arg : inspect(arg));
    }
    return result;
  }

  function formatNumber(number) {
    return Object.is(number, -0) ? '-0' : String(number);
  }

  // ------------------------------------------------------------------ events

  const eventStore = new WeakMap();
  const signalWatchers = new Map();
  const MAX_LISTENERS_DEFAULT = 10;

  function listenersOf(emitter, name, create) {
    let events = eventStore.get(emitter);
    if (events === undefined) {
      if (!create) return undefined;
      events = new Map();
      eventStore.set(emitter, events);
    }
    let list = events.get(name);
    if (list === undefined && create) {
      list = [];
      events.set(name, list);
    }
    return list;
  }

  function addListener(emitter, name, listener, once, prepend) {
    if (typeof listener !== 'function') throw invalidArgType('listener', 'of type function', listener);
    if (listenersOf(emitter, 'newListener', false) !== undefined && name !== 'newListener') {
      emitter.emit('newListener', name, listener);
    }
    const list = listenersOf(emitter, name, true);
    const entry = { listener, once };
    if (prepend) list.unshift(entry); else list.push(entry);
    if (emitter === process && typeof name === 'string') signalAdded(name);
    return emitter;
  }

  function removeListener(emitter, name, listener) {
    const list = listenersOf(emitter, name, false);
    if (list === undefined) return emitter;
    for (let index = list.length - 1; index >= 0; index--) {
      if (list[index].listener === listener) {
        list.splice(index, 1);
        break;
      }
    }
    if (list.length === 0) {
      eventStore.get(emitter).delete(name);
      if (emitter === process && typeof name === 'string') signalRemoved(name);
    }
    return emitter;
  }

  const emitterMethods = {
    on(name, listener) { return addListener(this, name, listener, false, false); },
    addListener(name, listener) { return addListener(this, name, listener, false, false); },
    once(name, listener) { return addListener(this, name, listener, true, false); },
    prependListener(name, listener) { return addListener(this, name, listener, false, true); },
    prependOnceListener(name, listener) { return addListener(this, name, listener, true, true); },
    off(name, listener) { return removeListener(this, name, listener); },
    removeListener(name, listener) { return removeListener(this, name, listener); },
    removeAllListeners(name) {
      const events = eventStore.get(this);
      if (events === undefined) return this;
      const names = name === undefined ? Array.from(events.keys()) : [name];
      for (const each of names) {
        events.delete(each);
        if (this === process && typeof each === 'string') signalRemoved(each);
      }
      return this;
    },
    emit(name, ...args) {
      const list = listenersOf(this, name, false);
      if (list === undefined || list.length === 0) {
        if (name === 'error') {
          const error = args[0];
          if (error instanceof Error) throw error;
          throw makeError(Error, 'ERR_UNHANDLED_ERROR', `Unhandled error. (${inspect(error)})`);
        }
        return false;
      }
      for (const entry of list.slice()) {
        if (entry.once) removeListener(this, name, entry.listener);
        entry.listener.apply(this, args);
      }
      return true;
    },
    listenerCount(name) {
      const list = listenersOf(this, name, false);
      return list === undefined ? 0 : list.length;
    },
    listeners(name) {
      const list = listenersOf(this, name, false);
      return list === undefined ? [] : list.map((entry) => entry.listener);
    },
    rawListeners(name) { return emitterMethods.listeners.call(this, name); },
    eventNames() {
      const events = eventStore.get(this);
      return events === undefined ? [] : Array.from(events.keys());
    },
    setMaxListeners() { return this; },
    getMaxListeners() { return MAX_LISTENERS_DEFAULT; },
  };

  // ------------------------------------------------------------------ process

  const process = Object.create(Object.create(null, Object.fromEntries(
    Object.keys(emitterMethods).map((name) => [name, { value: emitterMethods[name], writable: true, configurable: true }]),
  )));
  ObjectDefineProperty(process, Symbol.toStringTag, { value: 'process', configurable: true });

  function signalAdded(name) {
    if (!/^SIG[A-Z0-9]+$/.test(name) || signalWatchers.has(name)) return;
    const id = host.signalWatch(name);
    if (id !== undefined) signalWatchers.set(name, id);
  }

  function signalRemoved(name) {
    const id = signalWatchers.get(name);
    if (id === undefined) return;
    signalWatchers.delete(name);
    host.signalUnwatch(id);
  }

  host.onSignal = (name) => { process.emit(name, name, host.signals[name]); };

  let storedExitCode;
  ObjectDefineProperty(process, 'exitCode', {
    enumerable: true,
    configurable: false,
    get() { return storedExitCode; },
    set(code) {
      if (code !== undefined && code !== null) {
        if (typeof code === 'string' && /^-?\d+$/.test(code)) {
          code = Number(code);
        } else if (!Number.isInteger(code)) {
          throw invalidArgType('code', 'of type number', code);
        }
      }
      storedExitCode = code === null ? undefined : code;
    },
  });

  process.version = config.version;
  process.versions = {};
  process.arch = config.arch;
  process.platform = config.platform;
  process.release = { name: config.releaseName };
  process.env = pm.createEnv();
  process._exiting = false;
  process.features = {};
  process.config = { variables: {} };
  pm.patchProcessObject(process);
  process.nextTick = host.nextTick;
  hide(process, 'reallyExit', pm.reallyExit);

  const hrValues = pm.hrtimeBuffer;
  const hrBigint = new BigUint64Array(hrValues.buffer, 0, 1);
  process.hrtime = function hrtime(previous) {
    pm.hrtime();
    let seconds = hrValues[0] * 0x100000000 + hrValues[1];
    let nanoseconds = hrValues[2];
    if (previous !== undefined) {
      if (!Array.isArray(previous)) throw invalidArgType('time', 'an instance of Array', previous);
      if (previous.length !== 2) {
        throw makeError(RangeError, 'ERR_OUT_OF_RANGE',
          `The value of "time" is out of range. It must be 2. Received ${previous.length}`);
      }
      seconds -= previous[0];
      nanoseconds -= previous[1];
      if (nanoseconds < 0) { seconds--; nanoseconds += 1e9; }
    }
    return [seconds, nanoseconds];
  };
  process.hrtime.bigint = function bigint() {
    pm.hrtimeBigInt();
    return hrBigint[0];
  };
  process.cwd = pm.cwd;
  process.chdir = function chdir(directory) {
    if (typeof directory !== 'string') throw invalidArgType('directory', 'of type string', directory);
    pm.chdir(directory);
  };
  process.umask = function umask(mask) {
    if (typeof mask === 'string') {
      if (!/^[0-7]+$/.test(mask)) {
        throw makeError(TypeError, 'ERR_INVALID_ARG_VALUE',
          `The argument 'mask' must be a 32-bit unsigned integer or an octal string. Received ${inspect(mask)}`);
      }
      mask = parseInt(mask, 8);
    }
    return pm.umask(mask);
  };
  process.uptime = pm.uptime;
  process.memoryUsage = function memoryUsage() {
    const values = new Float64Array(5);
    pm.memoryUsage(values);
    return { rss: values[0], heapTotal: values[1], heapUsed: values[2], external: values[3], arrayBuffers: values[4] };
  };
  process.memoryUsage.rss = pm.rss;
  process.cpuUsage = function cpuUsage(previous) {
    const values = new Float64Array(2);
    pm.cpuUsage(values);
    if (previous === undefined) return { user: values[0], system: values[1] };
    return { user: values[0] - previous.user, system: values[1] - previous.system };
  };
  process.resourceUsage = function resourceUsage() {
    const v = new Float64Array(16);
    pm.resourceUsage(v);
    return {
      userCPUTime: v[0], systemCPUTime: v[1], maxRSS: v[2], sharedMemorySize: v[3], unsharedDataSize: v[4],
      unsharedStackSize: v[5], minorPageFault: v[6], majorPageFault: v[7], swappedOut: v[8], fsRead: v[9],
      fsWrite: v[10], ipcSent: v[11], ipcReceived: v[12], signalsCount: v[13], voluntaryContextSwitches: v[14],
      involuntaryContextSwitches: v[15],
    };
  };
  process.kill = function kill(pid, signal) {
    if (pid !== (pid | 0)) throw invalidArgType('pid', 'of type number', pid);
    let number;
    if (signal === undefined) number = host.signals.SIGTERM;
    else if (typeof signal === 'number') number = signal;
    else if (typeof signal === 'string' && host.signals[signal] !== undefined) number = host.signals[signal];
    else throw makeError(TypeError, 'ERR_UNKNOWN_SIGNAL', `Unknown signal: ${String(signal)}`);
    const result = pm._kill(pid, number);
    if (result !== 0) {
      const error = new Error(`kill ${uv.errname(result)}`);
      error.errno = result;
      error.code = uv.errname(result);
      error.syscall = 'kill';
      throw error;
    }
    return true;
  };
  process.abort = pm.abort;
  process.loadEnvFile = pm.loadEnvFile;
  process.exit = function exit(code) {
    if (code !== undefined) process.exitCode = code;
    if (!process._exiting) {
      process._exiting = true;
      process.emit('exit', process.exitCode || 0);
    }
    process.reallyExit(process.exitCode || 0);
  };
  process.emitWarning = function emitWarning(warning, type, code) {
    let name = 'Warning';
    if (typeof type === 'object' && type !== null) { code = type.code; type = type.type; }
    if (typeof type === 'string') name = type;
    const error = warning instanceof Error ? warning : new Error(String(warning));
    if (!(warning instanceof Error)) error.name = name;
    if (typeof code === 'string') error.code = code;
    if (config.flags.noWarnings || (name === 'DeprecationWarning' && config.flags.noDeprecation)) return;
    process.nextTick(() => {
      process.emit('warning', error);
      let text = `(node:${process.pid}) ${code ? `[${code}] ` : ''}${error.name}: ${error.message}\n`;
      if (!warningHintShown) {
        warningHintShown = true;
        text += `(Use \`node --trace-warnings ...\` to show where the warning was created)\n`;
      }
      host.write(2, text);
    });
  };
  let warningHintShown = false;

  function makeStream(fd) {
    const stream = {
      fd,
      isTTY: false,
      writable: true,
      write(chunk, encoding, callback) {
        if (typeof encoding === 'function') callback = encoding;
        host.write(fd, typeof chunk === 'string' ? chunk : String.fromCharCode(...chunk));
        if (typeof callback === 'function') process.nextTick(callback);
        return true;
      },
      end(chunk) { if (chunk !== undefined) stream.write(chunk); },
      on() { return stream; },
      once() { return stream; },
      off() { return stream; },
      removeListener() { return stream; },
      emit() { return false; },
    };
    return stream;
  }
  process.stdout = makeStream(1);
  process.stderr = makeStream(2);

  // ------------------------------------------------------------------ console

  let groupIndent = '';
  const counts = new Map();
  const clocks = new Map();

  function writeLine(fd, text) {
    if (groupIndent !== '') text = text.split('\n').map((line) => groupIndent + line).join('\n');
    host.write(fd, `${text}\n`);
  }

  const console = {
    log(...args) { writeLine(1, format(...args)); },
    info(...args) { writeLine(1, format(...args)); },
    debug(...args) { writeLine(1, format(...args)); },
    error(...args) { writeLine(2, format(...args)); },
    warn(...args) { writeLine(2, format(...args)); },
    trace(...args) {
      const holder = {};
      Error.captureStackTrace ? Error.captureStackTrace(holder) : (holder.stack = new Error().stack);
      writeLine(2, `Trace${args.length ? `: ${format(...args)}` : ''}\n${String(holder.stack).split('\n').slice(1).join('\n')}`);
    },
    dir(value, options) { writeLine(1, inspect(value, options)); },
    assert(condition, ...args) {
      if (!condition) {
        args[0] = `Assertion failed${args.length === 0 ? '' : `: ${args[0]}`}`;
        writeLine(2, format(...args));
      }
    },
    group(...args) { if (args.length > 0) console.log(...args); groupIndent += '  '; },
    groupEnd() { groupIndent = groupIndent.slice(0, Math.max(0, groupIndent.length - 2)); },
    count(label = 'default') {
      const next = (counts.get(label) || 0) + 1;
      counts.set(label, next);
      writeLine(1, `${label}: ${next}`);
    },
    countReset(label = 'default') { counts.delete(label); },
    time(label = 'default') { clocks.set(label, process.hrtime.bigint()); },
    timeEnd(label = 'default') {
      const started = clocks.get(label);
      if (started === undefined) return;
      clocks.delete(label);
      writeLine(1, `${label}: ${(Number(process.hrtime.bigint() - started) / 1e6).toFixed(3)}ms`);
    },
  };
  console.groupCollapsed = console.group;
  console.timeLog = function timeLog(label = 'default') {
    const started = clocks.get(label);
    if (started !== undefined) writeLine(1, `${label}: ${(Number(process.hrtime.bigint() - started) / 1e6).toFixed(3)}ms`);
  };

  // ------------------------------------------------------------------ timers

  const TIMEOUT_MAX = 2 ** 31 - 1;
  const timerList = [];
  const timerIds = new Map();
  let timerSequence = 0;
  let timerCounter = 0;
  let refedTimers = 0;
  let scheduledExpiry = -1;
  const immediateInfo = timersBinding.immediateInfo;
  let immediateQueue = [];

  function runNextTicks() { host.runTicks(); }

  function compareTimers(left, right) {
    return left._expiry !== right._expiry ? left._expiry - right._expiry : left._sequence - right._sequence;
  }

  function insertTimer(timer) {
    timer._idleStart = timersBinding.getLibuvNow();
    timer._expiry = timer._idleStart + timer._idleTimeout;
    timer._sequence = timerSequence++;
    let low = 0;
    let high = timerList.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (compareTimers(timerList[middle], timer) <= 0) low = middle + 1; else high = middle;
    }
    timerList.splice(low, 0, timer);
    timer._active = true;
    if (timer._refed) refedTimers++;
    reschedule();
  }

  function removeTimer(timer) {
    if (!timer._active) return;
    const index = timerList.indexOf(timer);
    if (index >= 0) timerList.splice(index, 1);
    timer._active = false;
    if (timer._refed) refedTimers--;
    reschedule();
  }

  function reschedule() {
    if (timerList.length === 0) {
      scheduledExpiry = -1;
      timersBinding.toggleTimerRef(false);
      return;
    }
    const first = timerList[0];
    if (scheduledExpiry !== first._expiry) {
      scheduledExpiry = first._expiry;
      timersBinding.scheduleTimer(Math.max(first._expiry - timersBinding.getLibuvNow(), 1));
    }
    timersBinding.toggleTimerRef(refedTimers > 0);
  }

  function processTimers(now) {
    scheduledExpiry = -1;
    let ranAny = false;
    while (timerList.length > 0 && timerList[0]._expiry <= now) {
      const timer = timerList.shift();
      timer._active = false;
      if (timer._refed) refedTimers--;
      if (ranAny) runNextTicks();
      ranAny = true;
      try {
        timer._onTimeout(...timer._args);
      } finally {
        if (timer._repeat !== null && !timer._destroyed && !timer._active) {
          timer._idleTimeout = timer._repeat;
          insertTimer(timer);
        }
      }
      now = Math.max(now, timersBinding.getLibuvNow());
    }
    if (timerList.length === 0) {
      scheduledExpiry = -1;
      return 0;
    }
    const first = timerList[0];
    scheduledExpiry = first._expiry;
    return refedTimers > 0 ? first._expiry : -first._expiry;
  }

  class Timeout {
    constructor(callback, after, args, repeat) {
      after *= 1;
      if (!(after >= 1 && after <= TIMEOUT_MAX)) {
        if (after > TIMEOUT_MAX) {
          process.emitWarning(`${after} does not fit into a 32-bit signed integer.\nTimeout duration was set to 1.`,
            'TimeoutOverflowWarning');
        }
        after = 1;
      }
      this._idleTimeout = after;
      this._onTimeout = callback;
      this._args = args;
      this._repeat = repeat ? after : null;
      this._destroyed = false;
      this._refed = true;
      this._active = false;
      this._id = ++timerCounter;
      insertTimer(this);
    }

    ref() {
      if (!this._refed) {
        this._refed = true;
        if (this._active) { refedTimers++; reschedule(); }
      }
      return this;
    }

    unref() {
      if (this._refed) {
        this._refed = false;
        if (this._active) { refedTimers--; reschedule(); }
      }
      return this;
    }

    hasRef() { return this._refed; }

    refresh() {
      if (!this._destroyed) {
        removeTimer(this);
        insertTimer(this);
      }
      return this;
    }

    close() {
      clearTimeout(this);
      return this;
    }

    [Symbol.toPrimitive]() {
      timerIds.set(this._id, this);
      return this._id;
    }
  }

  function requireCallback(callback) {
    if (typeof callback !== 'function') throw invalidArgType('callback', 'of type function', callback);
  }

  function setTimeout(callback, after, ...args) {
    requireCallback(callback);
    return new Timeout(callback, after, args, false);
  }

  function setInterval(callback, repeat, ...args) {
    requireCallback(callback);
    return new Timeout(callback, repeat, args, true);
  }

  function clearTimeout(timer) {
    if (timer && timer._onTimeout !== undefined) {
      timer._destroyed = true;
      removeTimer(timer);
      timerIds.delete(timer._id);
    } else if (typeof timer === 'number' || typeof timer === 'string') {
      const found = timerIds.get(Number(timer));
      if (found !== undefined) clearTimeout(found);
    }
  }

  class Immediate {
    constructor(callback, args) {
      this._onImmediate = callback;
      this._argv = args;
      this._destroyed = false;
      this._refed = true;
      immediateInfo[0]++;
      immediateInfo[1]++;
      if (immediateInfo[1] === 1) timersBinding.toggleImmediateRef(true);
      immediateQueue.push(this);
    }

    ref() {
      if (!this._refed) {
        this._refed = true;
        if (!this._destroyed && immediateInfo[1]++ === 0) timersBinding.toggleImmediateRef(true);
      }
      return this;
    }

    unref() {
      if (this._refed) {
        this._refed = false;
        if (!this._destroyed && --immediateInfo[1] === 0) timersBinding.toggleImmediateRef(false);
      }
      return this;
    }

    hasRef() { return this._refed; }
  }

  function setImmediate(callback, ...args) {
    requireCallback(callback);
    return new Immediate(callback, args);
  }

  function clearImmediate(immediate) {
    if (!immediate || immediate._destroyed || !(immediate instanceof Immediate)) return;
    immediate._destroyed = true;
    immediateInfo[0]--;
    if (immediate._refed && --immediateInfo[1] === 0) timersBinding.toggleImmediateRef(false);
  }

  function processImmediate() {
    const queue = immediateQueue;
    immediateQueue = [];
    let ranAny = false;
    for (let index = 0; index < queue.length; index++) {
      const immediate = queue[index];
      if (immediate._destroyed) continue;
      if (ranAny) runNextTicks();
      ranAny = true;
      immediate._destroyed = true;
      immediateInfo[0]--;
      if (immediate._refed) immediateInfo[1]--;
      try {
        immediate._onImmediate(...immediate._argv);
      } catch (error) {
        immediateQueue = queue.slice(index + 1).concat(immediateQueue);
        immediateInfo[2] = 1;
        throw error;
      }
    }
    immediateInfo[2] = 0;
  }

  timersBinding.setupTimers(processImmediate, processTimers);

  function queueMicrotask(callback) {
    requireCallback(callback);
    host.queueMicrotask(callback);
  }

  for (const [name, value] of Object.entries({
    setTimeout, setInterval, setImmediate, clearTimeout, clearInterval: clearTimeout, clearImmediate,
    queueMicrotask, console, process, global,
  })) {
    hide(global, name, value);
  }

  // ------------------------------------------------------------------ hooks

  function isError(value) {
    return value instanceof Error;
  }

  function formatError(error) {
    if (isError(error)) {
      const stack = typeof error.stack === 'string' && error.stack.length > 0
        ? error.stack : `${error.name}: ${error.message}`;
      const keys = Object.keys(error).filter((key) => key !== 'stack' && key !== 'message');
      if (keys.length === 0) return stack;
      return inspect(error, { depth: 2 });
    }
    return `Uncaught ${inspect(error)}\n(Use \`node --trace-uncaught ...\` to show where the exception was thrown)`;
  }

  let listenerFailure;

  function fatal(error, origin) {
    if (process.listenerCount('uncaughtException') > 0) {
      try {
        process.emit('uncaughtException', error, origin);
        return -1;
      } catch (failure) {
        listenerFailure = failure;
        return -2;
      }
    }
    try {
      if (!process._exiting) {
        process._exiting = true;
        process.exitCode = 1;
        process.emit('exit', 1);
      }
    } catch {
      // A failure in an exit listener does not replace the original error.
    }
    return typeof process.exitCode === 'number' ? process.exitCode : 1;
  }

  function makeUnhandledRejection(reason) {
    const error = new Error('This error originated either by throwing inside of an async function without a catch ' +
      'block, or by rejecting a promise which was not handled with .catch(). The promise rejected with the reason ' +
      `"${inspect(reason)}".`);
    error.name = 'UnhandledPromiseRejection';
    error.code = 'ERR_UNHANDLED_REJECTION';
    return error;
  }

  function processRejection(reason, promise, mode) {
    switch (mode) {
      case 'none':
        process.emit('unhandledRejection', reason, promise);
        return;
      case 'warn':
      case 'warn-with-error-code':
        if (!process.emit('unhandledRejection', reason, promise)) {
          process.emitWarning(isError(reason) ? reason : makeUnhandledRejection(reason), 'UnhandledPromiseRejectionWarning');
        }
        if (mode === 'warn-with-error-code') process.exitCode = 1;
        return;
      case 'strict':
        process.emit('unhandledRejection', reason, promise);
        throw isError(reason) ? reason : makeUnhandledRejection(reason);
      default:
        if (process.emit('unhandledRejection', reason, promise)) return;
        throw isError(reason) ? reason : makeUnhandledRejection(reason);
    }
  }

  return {
    beforeExit() { process.emit('beforeExit', process.exitCode || 0); },
    exit() {
      if (!process._exiting) {
        process._exiting = true;
        process.emit('exit', process.exitCode || 0);
      }
      return process.exitCode || 0;
    },
    fatal,
    listenerFailure() { return listenerFailure; },
    formatError,
    processRejection,
    print(value) { console.log(value); },
  };
})
