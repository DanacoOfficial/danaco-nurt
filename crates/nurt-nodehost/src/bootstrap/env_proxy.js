// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/src/bootstrap/env_proxy.js
// Responsibility:   The object behind process.env: string values, optional case folding of names, Node error for non-data descriptors.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

// The script is one function expression. The host calls it with an object
// that holds the initial variables and a flag that tells whether names are
// case-insensitive (Windows). The result is the Proxy that becomes
// process.env.
// oxlint-disable-next-line no-unused-expressions -- the host evaluates the file as one function expression
(function createEnvironmentProxy(initial, caseInsensitive) {
  'use strict';

  const target = {};
  const index = new Map();
  const fold = caseInsensitive ? (name) => name.toUpperCase() : (name) => name;

  // Stores the variable under the folded name.
  function store(name, value) {
    const folded = fold(name);
    const previous = index.get(folded);
    if (previous !== undefined && previous !== name) {
      delete target[previous];
    }
    index.set(folded, name);
    target[name] = value;
  }

  const names = Object.keys(initial);
  for (let i = 0; i < names.length; i++) {
    store(names[i], initial[names[i]]);
  }

  // Rejects the symbol used as the name of the variable.
  function rejectSymbol() {
    throw new TypeError('Cannot convert a Symbol value to a string');
  }

  return new Proxy(target, {
    // Reads the variable of the environment.
    get(object, name, receiver) {
      if (typeof name === 'symbol') {
        return Reflect.get(object, name, receiver);
      }
      const actual = index.get(fold(name));
      if (actual === undefined) {
        return Reflect.get(object, name, receiver);
      }
      return object[actual];
    },
    // Writes the variable of the environment.
    set(object, name, value) {
      if (typeof name === 'symbol') {
        rejectSymbol();
      }
      store(name, `${value}`);
      return true;
    },
    // Returns whether the variable exists.
    has(object, name) {
      if (typeof name === 'symbol') {
        return Reflect.has(object, name);
      }
      return index.has(fold(name)) || Reflect.has(object, name);
    },
    // Deletes the variable of the environment.
    deleteProperty(object, name) {
      if (typeof name === 'symbol') {
        return Reflect.deleteProperty(object, name);
      }
      const folded = fold(name);
      const actual = index.get(folded);
      if (actual !== undefined) {
        index.delete(folded);
        delete object[actual];
      }
      return true;
    },
    // Returns the descriptor of the variable.
    getOwnPropertyDescriptor(object, name) {
      if (typeof name === 'symbol') {
        return Reflect.getOwnPropertyDescriptor(object, name);
      }
      const actual = index.get(fold(name));
      if (actual === undefined) {
        return undefined;
      }
      return {
        value: object[actual],
        writable: true,
        enumerable: true,
        configurable: true,
      };
    },
    // Defines the variable of the environment.
    defineProperty(object, name, descriptor) {
      if (typeof name === 'symbol') {
        rejectSymbol();
      }
      if (descriptor.get !== undefined || descriptor.set !== undefined ||
          descriptor.configurable !== true || descriptor.writable !== true ||
          descriptor.enumerable !== true || !('value' in descriptor)) {
        const error = new TypeError(
          "'process.env' only accepts a configurable, writable, and " +
          'enumerable data descriptor');
        error.code = 'ERR_INVALID_OBJECT_DEFINE_PROPERTY';
        throw error;
      }
      store(name, `${descriptor.value}`);
      return true;
    },
  });
})

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
