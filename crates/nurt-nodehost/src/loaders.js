// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/src/loaders.js
// Responsibility:   The CommonJS loader of the node personality: Module, require, the module wrapper and the preload of -r.
// Dependencies:     native object of the host (loaders.rs)
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

// The host evaluates this file as a function expression and calls it with
// (native, process, console). `native` holds the functions that the resolver
// and the engine provide (see `install_natives` in loaders.rs). The function
// returns the loader object that the host calls: runMain, preload, prepareEval,
// loadCommonJs, requireBuiltin and exportNames.
// oxlint-disable-next-line no-unused-expressions -- the host evaluates the file as one function expression
(function loaders(native, process, console) {
  'use strict';

  const ObjectDefineProperty = Object.defineProperty;
  // Defines the hidden writable property of the target.
  const hidden = (target, name, value) => {
    ObjectDefineProperty(target, name, { value, writable: true, configurable: true, enumerable: false });
  };

  // Builds the error of the type with the code and the message.
  function codeError(Type, code, message) {
    const error = new Type(message);
    ObjectDefineProperty(error, 'code', { value: code, writable: true, configurable: true, enumerable: true });
    return error;
  }

  // Builds the error of the failed resolution.
  function resolveError(info) {
    const Type = info.errorKind === 'TypeError' ? TypeError : Error;
    const error = codeError(Type, info.code, info.message);
    if (info.path !== undefined) error.path = info.path;
    if (info.url !== undefined) error.url = info.url;
    if (info.requestPath !== undefined) error.requestPath = info.requestPath;
    if (info.code === 'MODULE_NOT_FOUND') error.requireStack = info.requireStack;
    return error;
  }

  // Returns the stack of the requiring modules.
  function requireStack(parent) {
    const stack = [];
    for (let module = parent; module; module = module.parent) {
      if (typeof module.filename === 'string') stack.push(module.filename);
    }
    return stack;
  }

  let mainModule;

  class Module {
    // Creates the module with the identifier and the parent.
    constructor(id = '', parent) {
      this.id = id;
      this.path = native.dirname(id);
      this.exports = {};
      this.filename = null;
      this.loaded = false;
      this.children = [];
      this.paths = [];
      this.parent = parent;
      if (parent && Array.isArray(parent.children)) parent.children.push(this);
    }

    // Loads the module of the identifier.
    require(id) {
      if (typeof id !== 'string') {
        throw codeError(TypeError, 'ERR_INVALID_ARG_TYPE',
          `The "id" argument must be of type string. Received ${id === null ? 'null' : typeof id}`);
      }
      if (id === '') {
        throw codeError(TypeError, 'ERR_INVALID_ARG_VALUE', "The argument 'id' must be a non-empty string. Received ''");
      }
      return Module._load(id, this, false);
    }

    // Loads the file of the module.
    load(filename) {
      this.filename = filename;
      this.paths = native.nodeModulePaths(native.dirname(filename));
      Module._extensions[findExtension(filename)](this, filename);
      this.loaded = true;
    }

    // Compiles the content and runs it as the module.
    _compile(content, filename) {
      return runCompiled(this, native.compile(filename, content), filename);
    }
  }

  Module._cache = Object.create(null);
  Module._extensions = Object.create(null);
  Module.Module = Module;
  Module.builtinModules = native.builtinIds();
  Module.isBuiltin = (name) => typeof name === 'string' && native.isBuiltin(name);
  Module.wrap = (script) => `(function (exports, require, module, __filename, __dirname) { ${script}\n});`;
  Module.wrapper = ['(function (exports, require, module, __filename, __dirname) { ', '\n});'];
  Module._nodeModulePaths = (from) => native.nodeModulePaths(from);

  // Finds the extension handler of the file name.
  function findExtension(filename) {
    const base = native.basename(filename);
    let index = base.indexOf('.', 1);
    while (index !== -1) {
      const extension = base.slice(index);
      if (extension in Module._extensions) return extension;
      index = base.indexOf('.', index + 1);
    }
    return '.js';
  }

  // Runs the compiled wrapper of the module.
  function runCompiled(module, wrapper, filename) {
    const dirname = native.dirname(filename);
    const exports = module.exports;
    return wrapper.call(exports, exports, makeRequire(module), module, filename, dirname);
  }

  // Removes the byte order mark from the text.
  function stripBom(text) {
    return text.charCodeAt(0) === 0xFEFF ? text.slice(1) : text;
  }

  // Loads the script file as the module.
  Module._extensions['.js'] = function loadScript(module, filename) {
    const format = native.fileFormat(filename);
    if (format === 'module') {
      module.exports = native.requireEsm(filename);
      return;
    }
    if (format === 'typescript' || format === 'unknown') {
      throw codeError(TypeError, 'ERR_UNKNOWN_FILE_EXTENSION',
        `Unknown file extension "${native.extname(filename)}" for ${filename}`);
    }
    if (format === 'addon') {
      Module._extensions['.node'](module, filename);
      return;
    }
    if (format === 'json') {
      Module._extensions['.json'](module, filename);
      return;
    }
    const content = native.readFile(filename);
    let wrapper;
    try {
      wrapper = native.compile(filename, content);
    } catch (error) {
      if (format === 'detect' && error instanceof SyntaxError && native.isModuleSyntax(content, filename)) {
        module.exports = native.requireEsm(filename);
        return;
      }
      throw error;
    }
    runCompiled(module, wrapper, filename);
  };

  // Loads the JSON file as the module.
  Module._extensions['.json'] = function loadJson(module, filename) {
    const content = native.readFile(filename);
    try {
      module.exports = JSON.parse(stripBom(content));
    } catch (error) {
      error.message = `${filename}: ${error.message}`;
      throw error;
    }
  };

  // Loads the native addon as the module.
  Module._extensions['.node'] = function loadAddon(module, filename) {
    if (typeof process.dlopen !== 'function') {
      throw codeError(Error, 'ERR_DLOPEN_FAILED', `Cannot load the native addon ${filename}: addons are not supported by this build`);
    }
    return process.dlopen(module, filename);
  };

  const timersExports = {};
  for (const name of ['setTimeout', 'setInterval', 'setImmediate', 'clearTimeout', 'clearInterval', 'clearImmediate']) {
    timersExports[name] = globalThis[name];
  }

  // Returns the built-in module of the identifier.
  function loadBuiltin(id) {
    switch (id) {
      case 'module': return Module;
      case 'process': return process;
      case 'console': return console;
      case 'timers': return timersExports;
      default: break;
    }
    const loaded = native.requireBuiltin(id);
    if (loaded !== undefined) return loaded;
    throw codeError(Error, 'ERR_BUILTIN_UNAVAILABLE', `The built-in module '${id}' is not available in this build`);
  }

  // Resolves the request to the file name.
  function resolveFilename(request, parent, isMain, options, forResolve) {
    const paths = options && Array.isArray(options.paths) ? options.paths : undefined;
    const info = native.cjsResolve(request, parent ? parent.filename : undefined, requireStack(parent), isMain, paths, forResolve);
    if (info.kind === 'error') throw resolveError(info);
    return info;
  }

  // Resolves the request to the file name for the module system.
  Module._resolveFilename = function resolveFilenameOf(request, parent, isMain, options) {
    const info = resolveFilename(request, parent, Boolean(isMain), options, true);
    return info.kind === 'builtin' ? request : info.value;
  };

  // Loads the module of the request.
  Module._load = function load(request, parent, isMain) {
    const info = resolveFilename(request, parent, Boolean(isMain), undefined, false);
    if (info.kind === 'builtin') return loadBuiltin(info.value);
    const filename = info.value;
    const cached = Module._cache[filename];
    if (cached !== undefined) {
      if (parent && Array.isArray(parent.children) && !parent.children.includes(cached)) parent.children.push(cached);
      return cached.exports;
    }
    const module = new Module(filename, parent);
    if (isMain) {
      mainModule = module;
      process.mainModule = module;
      module.id = '.';
    }
    Module._cache[filename] = module;
    let failed = true;
    try {
      module.load(filename);
      failed = false;
    } finally {
      if (failed) {
        delete Module._cache[filename];
        if (parent && Array.isArray(parent.children)) {
          const position = parent.children.indexOf(module);
          if (position !== -1) parent.children.splice(position, 1);
        }
      }
    }
    return module.exports;
  };

  // Builds the require function of the module.
  function makeRequire(module) {
    // Loads the module of the identifier for the module.
    const require = function require(id) {
      return module.require(id);
    };
    // Resolves the request to the file name.
    require.resolve = function resolve(request, options) {
      if (typeof request !== 'string') {
        throw codeError(TypeError, 'ERR_INVALID_ARG_TYPE',
          `The "request" argument must be of type string. Received ${request === null ? 'null' : typeof request}`);
      }
      return Module._resolveFilename(request, module, false, options);
    };
    // Returns the lookup paths of the request.
    require.resolve.paths = function paths(request) {
      return native.lookupPaths(request, module.filename);
    };
    ObjectDefineProperty(require, 'main', { get() { return mainModule; }, enumerable: true, configurable: true });
    require.extensions = Module._extensions;
    require.cache = Module._cache;
    return require;
  }

  // Creates the require function for the file name.
  Module.createRequire = function createRequire(filename) {
    let path = filename;
    if (typeof path === 'object' && path !== null && typeof path.href === 'string') path = path.href;
    if (typeof path !== 'string') {
      throw codeError(TypeError, 'ERR_INVALID_ARG_VALUE', "The argument 'filename' must be a file URL object, file URL string, or absolute path string.");
    }
    if (path.startsWith('file:')) path = native.fileUrlToPath(path);
    const module = new Module(path);
    module.filename = path;
    module.paths = native.nodeModulePaths(native.dirname(path));
    return makeRequire(module);
  };

  // Creates the parent module of the preloaded modules.
  function preloadParent() {
    const directory = native.cwdDirectory();
    const parent = new Module('internal/preload');
    parent.filename = directory;
    parent.paths = native.nodeModulePaths(native.cwd());
    return parent;
  }

  // Prepares the module for the evaluation of the script text.
  function prepareEval(name) {
    const module = new Module(name);
    module.filename = `${native.cwdDirectory()}${name}`;
    module.paths = native.nodeModulePaths(native.cwd());
    const require = makeRequire(module);
    hidden(globalThis, 'module', module);
    hidden(globalThis, 'exports', module.exports);
    hidden(globalThis, 'require', require);
    hidden(globalThis, '__filename', name);
    hidden(globalThis, '__dirname', '.');
  }

  return {
    // Runs the main file.
    runMain(filename) {
      Module._load(filename, undefined, true);
    },
    // Preloads the module of the request.
    preload(request) {
      Module._load(request, preloadParent(), false);
    },
    prepareEval,
    // Loads the file as the CommonJS module.
    loadCommonJs(filename) {
      return Module._load(filename, undefined, false);
    },
    requireBuiltin: loadBuiltin,
    // Returns the names of the exports of the value.
    exportNames(value) {
      return value === null || (typeof value !== 'object' && typeof value !== 'function')
        ? [] : Object.keys(value);
    },
  };
})

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
