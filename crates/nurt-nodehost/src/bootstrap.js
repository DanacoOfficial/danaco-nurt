// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/src/bootstrap.js
// Responsibility:   Process core, timers, console and event hooks that the host installs before the first script.
// Dependencies:     host object and internalBinding of the host
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

// The host evaluates this file as a function expression and calls it with
// (host, internalBinding, config). The function installs `process`, `console`,
// the timer functions and `queueMicrotask` on the global object and returns the
// object of the hooks that the host calls: beforeExit, exit, fatal,
// formatError, processRejection and print.
// oxlint-disable-next-line no-unused-expressions -- the host evaluates the file as one function expression
(function bootstrap(host, internalBinding, config) {
  'use strict';

  const timersBinding = internalBinding('timers');
  const pm = internalBinding('process_methods');
  const uv = internalBinding('uv');
  const global = globalThis;

  const ObjectDefineProperty = Object.defineProperty;
  // Defines the hidden writable property of the target.
  const hide = (target, name, value) => {
    ObjectDefineProperty(target, name, { value, writable: true, configurable: true, enumerable: false });
    return value;
  };

  // Builds the error of the type with the code and the message.
  function makeError(Type, code, message) {
    const error = new Type(message);
    ObjectDefineProperty(error, 'code', { value: code, writable: true, configurable: true, enumerable: true });
    return error;
  }

  // Describes the received value for the error message.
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

  // Builds the error for the argument of the invalid type.
  function invalidArgType(name, expected, value) {
    return makeError(TypeError, 'ERR_INVALID_ARG_TYPE',
      `The "${name}" argument must be ${expected}. Received ${describeReceived(value)}`);
  }

  // The engine builds `error.stack` from the frames alone, without the line
  // `Name: message` that V8 puts first, and its call sites have no
  // `toString`. The host gives the call sites the methods of the V8 stack
  // trace API and installs the default `Error.prepareStackTrace` of V8, so
  // that `error.stack` starts with `Error: message` as in Node.js. The realm
  // of the library replaces the function with its own, which formats the call
  // sites with the same `toString`.
  function callSitePrototype() {
    const savedPrepare = Error.prepareStackTrace;
    const savedLimit = Error.stackTraceLimit;
    let sites;
    try {
      Error.stackTraceLimit = 1;
      Error.prepareStackTrace = (_, trace) => trace;
      sites = new Error().stack;
    } finally {
      Error.prepareStackTrace = savedPrepare;
      Error.stackTraceLimit = savedLimit;
    }
    return Array.isArray(sites) && sites.length > 0 ? Object.getPrototypeOf(sites[0]) : null;
  }

  // Returns the location of the call site as text.
  function callSiteLocation(site) {
    if (site.isNative()) return 'native';
    let location = site.getFileName() || '<anonymous>';
    const line = site.getLineNumber();
    if (typeof line === 'number' && line > 0) {
      location += `:${line}`;
      const column = site.getColumnNumber();
      if (typeof column === 'number' && column > 0) location += `:${column}`;
    }
    return location;
  }

  const callSiteMethods = {
    // Formats the call site as a line of the stack trace.
    toString() {
      const location = callSiteLocation(this);
      const name = this.getFunctionName();
      if (this.isConstructor()) return `new ${name || '<anonymous>'} (${location})`;
      return name ? `${name} (${location})` : location;
    },
    getTypeName() { return null; },
    getMethodName() { return null; },
    getEvalOrigin() { return undefined; },
    getScriptNameOrSourceURL() { return this.getFileName(); },
    getScriptHash() { return ''; },
    getThis() { return undefined; },
    getEnclosingLineNumber() { return this.getLineNumber(); },
    getEnclosingColumnNumber() { return this.getColumnNumber(); },
    getPosition() { return 0; },
    getPromiseIndex() { return null; },
    isToplevel() { return this.getFunction() === undefined || this.getFunctionName() === null; },
    isEval() { return false; },
    isAsync() { return false; },
    isPromiseAll() { return false; },
  };

  const siteProto = callSitePrototype();
  if (siteProto !== null) {
    for (const [name, method] of Object.entries(callSiteMethods)) {
      if (!Object.prototype.hasOwnProperty.call(siteProto, name)) hide(siteProto, name, method);
    }
  }

  const ErrorPrototypeToString = Error.prototype.toString;

  // Prepares the stack trace of the error.
  function prepareStackTrace(error, trace) {
    let head;
    try {
      head = ErrorPrototypeToString.call(error);
    } catch {
      head = 'Error';
    }
    return trace.length === 0 ? head : `${head}\n    at ${trace.join('\n    at ')}`;
  }

  // The engine reads the function through the accessor `prepareStackTrace` of
  // `Error`; a data property with the same name hides the accessor, so the
  // function is assigned and the accessor is kept for `adoptLibrary`.
  const prepareStackTraceAccessor = Object.getOwnPropertyDescriptor(Error, 'prepareStackTrace');
  Error.prepareStackTrace = prepareStackTrace;

  // ------------------------------------------------------------------ inspect

  // Quotes the text with the suitable quotation marks.
  function quote(text) {
    const single = text.includes("'");
    const double = text.includes('"');
    let mark = "'";
    if (single) mark = double ? (text.includes('`') ? "'" : '`') : '"';
    // oxlint-disable-next-line no-control-regex -- the control characters are the ones to escape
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

  // Formats the key of the property.
  function formatKey(key) {
    if (typeof key === 'symbol') return `[${key.toString()}]`;
    return identifier.test(key) ? key : quote(key);
  }

  // Reduces the output of the object to a single string when it fits.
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

  // Returns the text representation of the value.
  function inspect(value, options) {
    const settings = Object.assign({ depth: 2, compact: 3 }, options);
    return formatValue(value, settings, 0, []);
  }

  // Formats the primitive value.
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

  // Formats the value with the settings.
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

  // Formats the body of the object.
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

  // Formats the arguments with the format string.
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

  // Formats the number and keeps the negative zero.
  function formatNumber(number) {
    return Object.is(number, -0) ? '-0' : String(number);
  }

  // ------------------------------------------------------------------ events

  const eventStore = new WeakMap();
  const signalWatchers = new Map();
  const MAX_LISTENERS_DEFAULT = 10;
  // The IPC channel of a child process, see `openIpcChannel`.
  let channelPending = false;
  let channelFd;
  let channelMode;

  // Returns the list of the listeners of the event and creates it when requested.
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

  // Adds the listener of the event.
  function addListener(emitter, name, listener, once, prepend) {
    if (typeof listener !== 'function') throw invalidArgType('listener', 'of type function', listener);
    if (channelPending && emitter === process && (name === 'message' || name === 'disconnect')) openIpcChannel();
    if (listenersOf(emitter, 'newListener', false) !== undefined && name !== 'newListener') {
      emitter.emit('newListener', name, listener);
    }
    const list = listenersOf(emitter, name, true);
    const entry = { listener, once };
    if (prepend) list.unshift(entry); else list.push(entry);
    if (emitter === process && typeof name === 'string') signalAdded(name);
    return emitter;
  }

  // Removes the listener of the event.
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
    // Removes all listeners of the event or of every event.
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
    // Calls the listeners of the event with the arguments.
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
    // Returns the number of the listeners of the event.
    listenerCount(name) {
      const list = listenersOf(this, name, false);
      return list === undefined ? 0 : list.length;
    },
    // Returns the listeners of the event.
    listeners(name) {
      const list = listenersOf(this, name, false);
      return list === undefined ? [] : list.map((entry) => entry.listener);
    },
    rawListeners(name) { return emitterMethods.listeners.call(this, name); },
    // Returns the names of the events that have listeners.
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

  // Starts watching the signal when the first listener is added.
  function signalAdded(name) {
    if (!/^SIG[A-Z0-9]+$/.test(name) || signalWatchers.has(name)) return;
    const id = host.signalWatch(name);
    if (id !== undefined) signalWatchers.set(name, id);
  }

  // Stops watching the signal when the last listener is removed.
  function signalRemoved(name) {
    const id = signalWatchers.get(name);
    if (id === undefined) return;
    signalWatchers.delete(name);
    host.signalUnwatch(id);
  }

  host.onSignal = (name) => { process.emit(name, name, host.signals[name]); };

  let storedExitCode;
  // Defines the exit code property of the process.
  ObjectDefineProperty(process, 'exitCode', {
    enumerable: true,
    configurable: false,
    get() { return storedExitCode; },
    // Validates and stores the exit code.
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
  // Returns the high resolution time of the process.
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
  // Returns the high resolution time as a bigint.
  process.hrtime.bigint = function bigint() {
    pm.hrtimeBigInt();
    return hrBigint[0];
  };
  process.cwd = pm.cwd;
  // Changes the working directory of the process.
  process.chdir = function chdir(directory) {
    if (typeof directory !== 'string') throw invalidArgType('directory', 'of type string', directory);
    pm.chdir(directory);
  };
  // Reads or sets the file creation mask.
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
  process.dlopen = pm.dlopen;
  // `process.report` comes from `internal/process/report`, which starts the
  // library, so the getter loads it on the first use, as `initializeReport`
  // of `internal/process/pre_execution` does.
  ObjectDefineProperty(process, 'report', {
    get() {
      return host.startLibrary()('internal/process/report').report;
    },
    enumerable: true,
    configurable: true,
  });
  // Returns the memory usage of the process.
  process.memoryUsage = function memoryUsage() {
    const values = new Float64Array(5);
    pm.memoryUsage(values);
    return { rss: values[0], heapTotal: values[1], heapUsed: values[2], external: values[3], arrayBuffers: values[4] };
  };
  process.memoryUsage.rss = pm.rss;
  // Returns the processor usage of the process.
  process.cpuUsage = function cpuUsage(previous) {
    const values = new Float64Array(2);
    pm.cpuUsage(values);
    if (previous === undefined) return { user: values[0], system: values[1] };
    return { user: values[0] - previous.user, system: values[1] - previous.system };
  };
  // Returns the resource usage of the process.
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
  // Sends the signal to the process.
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
  // Exits the process with the code.
  process.exit = function exit(code) {
    if (code !== undefined) process.exitCode = code;
    if (!process._exiting) {
      process._exiting = true;
      process.emit('exit', process.exitCode || 0);
    }
    process.reallyExit(process.exitCode || 0);
  };
  // Emits the warning of the process.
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

  // The standard output streams. Node creates them lazily in the thread
  // switch module of its bootstrap; that module also installs its own signal
  // listeners, which the host handles itself, so the streams are built here.
  // Each one is a `Writable` of the library whose writes go synchronously
  // through `host.write`, the path of `console`, so the order of the output
  // does not change. The library starts on the first access, and the
  // descriptor is never closed.
  function makeStdioStream(fd) {
    const require = host.startLibrary();
    const { Writable } = require('stream');
    const { Buffer } = require('buffer');
    const stream = new Writable({
      decodeStrings: false,
      // Writes the chunk to the file descriptor.
      write(chunk, encoding, callback) {
        let text;
        if (typeof chunk !== 'string') {
          text = Buffer.from(chunk.buffer, chunk.byteOffset, chunk.byteLength).toString('utf8');
        } else if (encoding === 'utf8' || encoding === 'utf-8') {
          text = chunk;
        } else {
          text = Buffer.from(chunk, encoding).toString('utf8');
        }
        host.write(fd, text);
        callback();
      },
    });
    stream.fd = fd;
    stream.isTTY = false;
    stream._type = 'fs';
    stream._isStdio = true;
    stream.destroySoon = stream.destroy;
    // Destroys the stream and passes the error to the callback.
    stream._destroy = function destroy(error, callback) {
      callback(error);
      this._undestroy();
    };
    return stream;
  }
  for (const [name, fd] of [['stdout', 1], ['stderr', 2]]) {
    let stream;
    Object.defineProperty(process, name, {
      __proto__: null,
      configurable: true,
      enumerable: true,
      get() { return stream ??= makeStdioStream(fd); },
      set(value) { stream = value; },
    });
  }

  // The standard input stream. Node builds it in `getStdin` of the same
  // switch module, and the kind of descriptor 0 decides on the class: a
  // terminal gives a `tty.ReadStream`, a pipe or a socket a `net.Socket`, a
  // file an `fs.ReadStream`, and any other descriptor a `Readable` that ends
  // at once. The stream is created on the first access, so a script that does
  // not touch `process.stdin` never starts the library for it and never keeps
  // the loop alive on its account.
  function makeStdin() {
    const require = host.startLibrary();
    const fd = 0;
    let stdin;
    switch (require('internal/util').guessHandleType(fd)) {
      case 'TTY': {
        stdin = new (require('tty').ReadStream)(fd);
        break;
      }
      case 'FILE': {
        stdin = new (require('fs').ReadStream)(null, { fd, autoClose: false });
        break;
      }
      case 'PIPE':
      case 'TCP': {
        const net = require('net');
        // The descriptor may be the IPC channel, whose handle already exists.
        if (process.channel && process.channel.fd === fd) {
          stdin = new net.Socket({ handle: process.channel, readable: true, writable: false, manualStart: true });
        } else {
          stdin = new net.Socket({ fd, readable: true, writable: false, manualStart: true });
        }
        // The input stream must never be ended from the writing side.
        stdin._writableState.ended = true;
        break;
      }
      default: {
        const { Readable } = require('stream');
        stdin = new Readable({ read() {} });
        stdin.push(null);
      }
    }
    stdin.fd = fd;

    // The stream starts paused although the handle has not been told so yet,
    // so reading is stopped explicitly and the loop is free to end.
    if (stdin._handle?.readStop) {
      stdin._handle.reading = false;
      stdin._readableState.reading = false;
      stdin._handle.readStop();
    }

    // A call of `pause` stops the reading one tick later, which lets the
    // process end when nobody consumes the input any longer.
    const onpause = () => {
      if (!stdin._handle) return;
      if (stdin._handle.reading && !stdin.readableFlowing) {
        stdin._readableState.reading = false;
        stdin._handle.reading = false;
        stdin._handle.readStop();
      }
    };
    stdin.on('pause', () => { process.nextTick(onpause); });
    return stdin;
  }
  {
    let stdin;
    Object.defineProperty(process, 'stdin', {
      __proto__: null,
      configurable: true,
      enumerable: true,
      get() { return stdin ??= makeStdin(); },
      set(value) { stdin = value; },
    });
  }

  // ------------------------------------------------------------------ ipc

  // A process that `fork` or a `spawn` with an `ipc` entry started finds the
  // descriptor of the channel in `NODE_CHANNEL_FD` and the serialization in
  // `NODE_CHANNEL_SERIALIZATION_MODE`. Node removes both variables and opens
  // the channel in `setupChildProcessIpcChannel` before any user code runs.
  // The library starts lazily here, so the variables are removed at once and
  // the channel opens on the first use of `process.send`, `process.channel`,
  // `process.connected`, `process.disconnect` or of a `message` or
  // `disconnect` listener of `process`.
  const channelMembers = ['send', 'channel', 'connected', 'disconnect'];

  // Opens the channel of the inter-process communication.
  function openIpcChannel() {
    if (!channelPending) return;
    channelPending = false;
    for (const name of channelMembers) delete process[name];
    host.startLibrary()('child_process')._forkChild(channelFd, channelMode);
  }

  {
    const fd = Number.parseInt(process.env.NODE_CHANNEL_FD, 10);
    const mode = process.env.NODE_CHANNEL_SERIALIZATION_MODE;
    delete process.env.NODE_CHANNEL_FD;
    delete process.env.NODE_CHANNEL_SERIALIZATION_MODE;
    if (Number.isInteger(fd) && fd >= 0) {
      channelPending = true;
      channelFd = fd;
      channelMode = mode === 'advanced' ? 'advanced' : 'json';
      for (const name of channelMembers) {
        ObjectDefineProperty(process, name, {
          get() { openIpcChannel(); return process[name]; },
          set(value) { openIpcChannel(); process[name] = value; },
          enumerable: true,
          configurable: true,
        });
      }
    }
  }

  // ------------------------------------------------------------------ console

  let groupIndent = '';
  const counts = new Map();
  const clocks = new Map();

  // Writes the text of the console to the file descriptor with the group indentation.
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
    // Prints the message with the stack trace.
    trace(...args) {
      const holder = {};
      if (Error.captureStackTrace) Error.captureStackTrace(holder);
      else holder.stack = new Error().stack;
      writeLine(2, `Trace${args.length ? `: ${format(...args)}` : ''}\n${String(holder.stack).split('\n').slice(1).join('\n')}`);
    },
    dir(value, options) { writeLine(1, inspect(value, options)); },
    // Prints the failure message when the condition is false.
    assert(condition, ...args) {
      if (!condition) {
        args[0] = `Assertion failed${args.length === 0 ? '' : `: ${args[0]}`}`;
        writeLine(2, format(...args));
      }
    },
    group(...args) { if (args.length > 0) console.log(...args); groupIndent += '  '; },
    groupEnd() { groupIndent = groupIndent.slice(0, Math.max(0, groupIndent.length - 2)); },
    // Counts the calls with the label.
    count(label = 'default') {
      const next = (counts.get(label) || 0) + 1;
      counts.set(label, next);
      writeLine(1, `${label}: ${next}`);
    },
    countReset(label = 'default') { counts.delete(label); },
    time(label = 'default') { clocks.set(label, process.hrtime.bigint()); },
    // Stops the timer of the label and prints the elapsed time.
    timeEnd(label = 'default') {
      const started = clocks.get(label);
      if (started === undefined) return;
      clocks.delete(label);
      writeLine(1, `${label}: ${(Number(process.hrtime.bigint() - started) / 1e6).toFixed(3)}ms`);
    },
  };
  console.groupCollapsed = console.group;
  // Prints the elapsed time of the timer of the label.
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

  // The timers of the library (the modules `timers` and `internal/timers`)
  // keep their own lists and reach the binding through `libraryTimers`. The
  // binding has one timer handle and one pair of callbacks, so the host arms
  // the handle for the earlier expiry of both sides, references it while
  // either side holds a referenced timer and calls the callbacks of the
  // library from its own. The counters of `immediateInfo` are shared, so the
  // reference of the check handle follows the immediates of both sides.
  const library = { processTimers: null, processImmediate: null, expiry: 0, refed: false };

  // Returns the next expiry of the timers.
  function nextExpiry() {
    let expiry = timerList.length > 0 ? timerList[0]._expiry : 0;
    if (library.expiry > 0 && (expiry === 0 || library.expiry < expiry)) expiry = library.expiry;
    return expiry;
  }

  const libraryTimers = {
    // Registers the callbacks of the timers.
    setupTimers(immediateCallback, timersCallback) {
      library.processImmediate = immediateCallback;
      library.processTimers = timersCallback;
    },
    // Schedules the timer for the duration.
    scheduleTimer(duration) {
      library.expiry = timersBinding.getLibuvNow() + Math.max(duration, 1);
      reschedule();
    },
    // Sets whether the timer keeps the loop alive.
    toggleTimerRef(value) {
      library.refed = Boolean(value);
      reschedule();
    },
    // Sets whether the immediate keeps the loop alive.
    toggleImmediateRef(value) {
      timersBinding.toggleImmediateRef(value);
    },
    // Returns the current time of the loop.
    getLibuvNow() {
      return timersBinding.getLibuvNow();
    },
    immediateInfo: timersBinding.immediateInfo,
    timeoutInfo: timersBinding.timeoutInfo,
  };

  // Compares two timers by their expiry.
  function compareTimers(left, right) {
    return left._expiry !== right._expiry ? left._expiry - right._expiry : left._sequence - right._sequence;
  }

  // Inserts the timer into the list of timers.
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

  // Removes the timer from the list of timers.
  function removeTimer(timer) {
    if (!timer._active) return;
    const index = timerList.indexOf(timer);
    if (index >= 0) timerList.splice(index, 1);
    timer._active = false;
    if (timer._refed) refedTimers--;
    reschedule();
  }

  // Reschedules the native timer for the next expiry.
  function reschedule() {
    const expiry = nextExpiry();
    if (expiry === 0) {
      scheduledExpiry = -1;
      timersBinding.toggleTimerRef(false);
      return;
    }
    if (scheduledExpiry !== expiry) {
      scheduledExpiry = expiry;
      timersBinding.scheduleTimer(Math.max(expiry - timersBinding.getLibuvNow(), 1));
    }
    timersBinding.toggleTimerRef(refedTimers > 0 || library.refed);
  }

  // Runs the timers that have expired.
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
    if (library.processTimers !== null && library.expiry > 0 && library.expiry <= now) {
      if (ranAny) runNextTicks();
      // The expiry stays due until the library returns, so that a timer that
      // threw leaves the lists of the library for the next run of the handle.
      const next = library.processTimers(now);
      library.expiry = next === 0 ? 0 : Math.abs(next);
      library.refed = next > 0;
    }
    const expiry = nextExpiry();
    if (expiry === 0) {
      scheduledExpiry = -1;
      return 0;
    }
    scheduledExpiry = expiry;
    return refedTimers > 0 || library.refed ? expiry : -expiry;
  }

  class Timeout {
    // Creates the timer.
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

    // Makes the timer keep the loop alive.
    ref() {
      if (!this._refed) {
        this._refed = true;
        if (this._active) { refedTimers++; reschedule(); }
      }
      return this;
    }

    // Lets the loop end while the timer is pending.
    unref() {
      if (this._refed) {
        this._refed = false;
        if (this._active) { refedTimers--; reschedule(); }
      }
      return this;
    }

    hasRef() { return this._refed; }

    // Restarts the timer.
    refresh() {
      if (!this._destroyed) {
        removeTimer(this);
        insertTimer(this);
      }
      return this;
    }

    // Cancels the timer.
    close() {
      clearTimeout(this);
      return this;
    }

    [Symbol.toPrimitive]() {
      timerIds.set(this._id, this);
      return this._id;
    }
  }

  // Checks that the callback is a function.
  function requireCallback(callback) {
    if (typeof callback !== 'function') throw invalidArgType('callback', 'of type function', callback);
  }

  // Schedules the callback after the delay.
  function setTimeout(callback, after, ...args) {
    requireCallback(callback);
    return new Timeout(callback, after, args, false);
  }

  // Schedules the callback to repeat at the interval.
  function setInterval(callback, repeat, ...args) {
    requireCallback(callback);
    return new Timeout(callback, repeat, args, true);
  }

  // Cancels the timer.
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
    // Creates the immediate with the callback and the arguments.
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

    // Makes the immediate keep the loop alive.
    ref() {
      if (!this._refed) {
        this._refed = true;
        if (!this._destroyed && immediateInfo[1]++ === 0) timersBinding.toggleImmediateRef(true);
      }
      return this;
    }

    // Lets the loop end while the immediate is pending.
    unref() {
      if (this._refed) {
        this._refed = false;
        if (!this._destroyed && --immediateInfo[1] === 0) timersBinding.toggleImmediateRef(false);
      }
      return this;
    }

    hasRef() { return this._refed; }
  }

  // Schedules the callback to run after the current phase.
  function setImmediate(callback, ...args) {
    requireCallback(callback);
    return new Immediate(callback, args);
  }

  // Cancels the immediate.
  function clearImmediate(immediate) {
    if (!immediate || immediate._destroyed || !(immediate instanceof Immediate)) return;
    immediate._destroyed = true;
    immediateInfo[0]--;
    if (immediate._refed && --immediateInfo[1] === 0) timersBinding.toggleImmediateRef(false);
  }

  // Runs the queued immediates.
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
    if (library.processImmediate !== null) {
      if (ranAny) runNextTicks();
      library.processImmediate();
    }
  }

  timersBinding.setupTimers(processImmediate, processTimers);

  // Queues the callback as a microtask.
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

  // The globals that Node defines in `setupBuffer` of `internal/bootstrap/node`
  // and in the scripts `internal/bootstrap/web/exposed-*`, except the console,
  // the timers and `queueMicrotask`, which stay those of the host. `fetch` and
  // the classes of `undici` come from the bundle `internal/deps/undici/undici`.
  // Each global is an accessor that starts the library on the first use and
  // then replaces itself with the value, so `node -e 1` does not load the
  // library. The third
  // member of an entry tells whether the global is enumerable, as in Node.
  const libraryGlobals = [
    ['buffer', ['Buffer'], false],
    ['internal/url', ['URL', 'URLSearchParams', 'URLPattern'], false],
    ['internal/worker/clone_dom_exception', ['QuotaExceededError'], false],
    ['internal/abort_controller', ['AbortController', 'AbortSignal'], false],
    ['internal/event_target', ['Event', 'EventTarget', 'CustomEvent'], false],
    ['internal/encoding', ['TextEncoder', 'TextDecoder'], false],
    ['internal/webstreams/transformstream', ['TransformStream', 'TransformStreamDefaultController'], false],
    ['internal/webstreams/writablestream',
      ['WritableStream', 'WritableStreamDefaultController', 'WritableStreamDefaultWriter'], false],
    ['internal/webstreams/readablestream', [
      'ReadableStream', 'ReadableStreamDefaultReader', 'ReadableStreamBYOBReader', 'ReadableStreamBYOBRequest',
      'ReadableByteStreamController', 'ReadableStreamDefaultController',
    ], false],
    ['internal/webstreams/queuingstrategies', ['ByteLengthQueuingStrategy', 'CountQueuingStrategy'], false],
    ['internal/webstreams/encoding', ['TextEncoderStream', 'TextDecoderStream'], false],
    ['internal/webstreams/compression', ['CompressionStream', 'DecompressionStream'], false],
    ['internal/worker/js_transferable', ['structuredClone'], true],
    ['buffer', ['atob', 'btoa'], true],
    ['internal/worker/io', ['BroadcastChannel', 'MessageChannel', 'MessagePort'], false],
    ['internal/webworker', ['Worker'], false],
    ['internal/blob', ['Blob'], false],
    ['internal/file', ['File'], false],
    ['perf_hooks', [
      'Performance', 'PerformanceEntry', 'PerformanceMark', 'PerformanceMeasure', 'PerformanceObserver',
      'PerformanceObserverEntryList', 'PerformanceResourceTiming',
    ], false],
    ['perf_hooks', ['performance'], true],
    ['internal/crypto/webcrypto', ['crypto'], true],
    ['internal/crypto/webcrypto', ['Crypto', 'CryptoKey', 'SubtleCrypto'], false],
    ['internal/deps/undici/undici', ['fetch'], true],
    ['internal/deps/undici/undici', [
      'FormData', 'Headers', 'Request', 'Response', 'MessageEvent', 'CloseEvent', 'ErrorEvent',
      'EventSource', 'WebSocket',
    ], false],
  ];

  // Defines the global property with the value.
  function defineGlobal(name, value, enumerable) {
    ObjectDefineProperty(global, name, { value, writable: true, enumerable, configurable: true });
  }

  // Returns the value of the global from the library.
  function libraryValue(requireBuiltin, id, name) {
    const exports = requireBuiltin(id);
    if (id === 'internal/url' && name === 'URL') exports.installObjectURLMethods();
    return exports[name];
  }

  for (const [id, names, enumerable] of libraryGlobals) {
    for (const name of names) {
      // Defines the global that loads its value from the library on first access.
      ObjectDefineProperty(global, name, {
        get() {
          const value = libraryValue(host.startLibrary(), id, name);
          defineGlobal(name, value, enumerable);
          return value;
        },
        // Replaces the lazy global with the assigned value.
        set(value) {
          defineGlobal(name, value, enumerable);
        },
        enumerable,
        configurable: true,
      });
    }
  }

  // `DOMException` comes from the per-context scripts through the binding
  // `messaging`, which defines the global itself.
  ObjectDefineProperty(global, 'DOMException', {
    get() {
      host.startLibrary();
      delete global.DOMException;
      internalBinding('messaging').exposeLazyDOMExceptionProperty(global);
      return global.DOMException;
    },
    // Replaces the lazy global DOMException with the assigned value.
    set(value) {
      defineGlobal('DOMException', value, false);
    },
    enumerable: false,
    configurable: true,
  });

  // The specification keeps the target of a `WeakRef` alive until the end of the
  // job that created the reference or read it. The engine frees the target as
  // soon as its last strong reference goes, so `new WeakRef(value).deref()`
  // returned `undefined` and `fetch` (which `undici` builds that way) resolved
  // with no response. This subclass keeps the targets in a list that the next
  // turn of the loop empties.
  {
    const NativeWeakRef = global.WeakRef;
    const kept = [];
    class WeakRef extends NativeWeakRef {
      // Creates the weak reference and keeps the target alive until the end of the turn.
      constructor(target) {
        super(target);
        if (kept.push(target) === 1) {
          setImmediate(() => { kept.length = 0; }).unref();
        }
      }

      // Returns the target and keeps it alive until the end of the turn.
      deref() {
        const target = super.deref();
        if (target !== undefined && kept.push(target) === 1) {
          setImmediate(() => { kept.length = 0; }).unref();
        }
        return target;
      }
    }
    hide(global, 'WeakRef', WeakRef);
  }

  // `WebAssembly` comes from the binding `webassembly` (the engine `wasmtime`).
  // The accessor builds the namespace on the first use and then replaces
  // itself with the value, so `node -e 1` neither loads nor starts the engine.
  ObjectDefineProperty(global, 'WebAssembly', {
    get() {
      const value = internalBinding('webassembly').WebAssembly;
      defineGlobal('WebAssembly', value, false);
      return value;
    },
    // Replaces the global WebAssembly with the assigned value.
    set(value) {
      defineGlobal('WebAssembly', value, false);
    },
    enumerable: false,
    configurable: true,
  });

  // `Storage`, `localStorage` and `sessionStorage` come from
  // `internal/webstorage` unless `--no-experimental-webstorage` (or
  // `--no-webstorage`) is given, as `setupWebStorage` of
  // `internal/process/pre_execution` defines them. Without `--localstorage-file`
  // `localStorage` is not enumerable, and its getter warns once and returns
  // `undefined`. The library starts on the first use.
  const optionValues = internalBinding('options').getCLIOptionsValues();
  if (optionValues['--experimental-webstorage']) {
    const webstorage = () => host.startLibrary()('internal/webstorage');
    // Defines the global Storage that loads on first access.
    ObjectDefineProperty(global, 'Storage', {
      get() {
        const value = webstorage().Storage;
        defineGlobal('Storage', value, false);
        return value;
      },
      // Replaces the global Storage with the assigned value.
      set(value) {
        defineGlobal('Storage', value, false);
      },
      enumerable: false,
      configurable: true,
    });
    let localStorageValue;
    let localStorageReplaced = false;
    // Defines the global localStorage that loads on first access.
    ObjectDefineProperty(global, 'localStorage', {
      get() {
        return localStorageReplaced ? localStorageValue : webstorage().localStorage;
      },
      // Replaces the global localStorage with the assigned value.
      set(value) {
        localStorageReplaced = true;
        localStorageValue = value;
      },
      enumerable: optionValues['--localstorage-file'] !== '',
      configurable: true,
    });
    // Defines the global sessionStorage that loads on first access.
    ObjectDefineProperty(global, 'sessionStorage', {
      get() {
        const value = webstorage().sessionStorage;
        defineGlobal('sessionStorage', value, true);
        return value;
      },
      // Replaces the global sessionStorage with the assigned value.
      set(value) {
        defineGlobal('sessionStorage', value, true);
      },
      enumerable: true,
      configurable: true,
    });
  }

  // ------------------------------------------------------------------ hooks

  // Returns whether the value is an error.
  function isError(value) {
    return value instanceof Error;
  }

  // Formats the error for printing.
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

  // Handles the fatal error of the process.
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

  // Builds the error for the unhandled rejection.
  function makeUnhandledRejection(reason) {
    const error = new Error('This error originated either by throwing inside of an async function without a catch ' +
      'block, or by rejecting a promise which was not handled with .catch(). The promise rejected with the reason ' +
      `"${inspect(reason)}".`);
    error.name = 'UnhandledPromiseRejection';
    error.code = 'ERR_UNHANDLED_REJECTION';
    return error;
  }

  // Handles the rejected promise according to the mode.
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
    // Runs the exit handlers of the process.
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
    // `getInternalBinding` of the realm of the library: the bindings of the
    // host, with the timers of the library connected through `libraryTimers`.
    libraryInternalBinding(name) {
      return name === 'timers' ? libraryTimers : internalBinding(name);
    },
    // Called once after the realm of the library started: the callbacks of
    // `internal/timers` join the callbacks of the host.
    adoptLibrary(requireBuiltin) {
      // The realm defines `Error.prepareStackTrace` as a data property, which
      // hides the accessor of the engine; the accessor is put back and the
      // function of the realm is passed through it.
      const defined = Object.getOwnPropertyDescriptor(Error, 'prepareStackTrace');
      if (prepareStackTraceAccessor !== undefined && prepareStackTraceAccessor.set !== undefined &&
          defined !== undefined && 'value' in defined) {
        Object.defineProperty(Error, 'prepareStackTrace', prepareStackTraceAccessor);
        Error.prepareStackTrace = defined.value;
      }
      // `setupDebugEnv` of `internal/process/pre_execution`: the loggers of
      // `debuglog` fail until the value of `NODE_DEBUG` is known.
      requireBuiltin('internal/util/debuglog').initializeDebugEnv(process.env.NODE_DEBUG);
      // `setupBuffer` of `internal/bootstrap/node`: the bindings create the
      // buffers that they return with the prototype of `Buffer`.
      internalBinding('buffer').setBufferPrototype(requireBuiltin('buffer').Buffer.prototype);
      const { getTimerCallbacks } = requireBuiltin('internal/timers');
      const callbacks = getTimerCallbacks(runNextTicks);
      library.processImmediate = callbacks.processImmediate;
      library.processTimers = callbacks.processTimers;
    },
  };
})

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
