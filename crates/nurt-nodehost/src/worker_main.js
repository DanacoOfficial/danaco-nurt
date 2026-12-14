// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/src/worker_main.js
// Responsibility:   The entry of a worker thread: the message that loads the script, the standard streams and the report of uncaught errors.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

// The body of a function with the parameters `host`, `internals`, `require`
// and `context`. It is the counterpart of `lib/internal/main/worker_thread.js`
// on the runtime of the host: `host` and `internals` are the objects of the
// bootstrap of the host, `require` is the loader of the library for built-in
// modules (including the internal ones) and `context` describes the worker:
// `{ threadId, name, env }`, where `env` is `null` when the worker shares the
// environment of the process and an object of strings otherwise.
'use strict';

const { getEnvMessagePort } = internals.libraryInternalBinding('worker');
const workerIo = require('internal/worker/io');
const {
  LOAD_SCRIPT,
  UP_AND_RUNNING,
  ERROR_MESSAGE,
  COULD_NOT_SERIALIZE_ERROR,
  STDIO_PAYLOAD,
} = workerIo.messageTypes;

const port = getEnvMessagePort();

if (context.env !== null) {
  // The worker has its own copy of the environment: changes do not reach the
  // process or the parent.
  const copy = { __proto__: null };
  for (const key of Object.keys(context.env)) copy[key] = context.env[key];
  process.env = copy;
}

// The standard streams of a worker go to the parent as messages; the parent
// pipes them to its own streams unless it asked for them.
const hostWrite = host.write;
// Writes the text of the worker to the main thread.
host.write = function write(fd, text) {
  if (fd !== 1 && fd !== 2) return hostWrite.call(host, fd, text);
  port.postMessage({
    type: STDIO_PAYLOAD,
    stream: fd === 2 ? 'stderr' : 'stdout',
    chunks: [{ chunk: text, encoding: 'utf8' }],
  });
};

// An uncaught exception ends the worker; the parent receives the error.
const fatal = internals.fatal;
// Handles the fatal error of the worker.
internals.fatal = function workerFatal(error, origin) {
  const verdict = fatal.call(this, error, origin);
  if (verdict === -1 || verdict === -2) return verdict;
  try {
    const { serializeError } = require('internal/error_serdes');
    port.postMessage({ type: ERROR_MESSAGE, error: serializeError(error) });
  } catch {
    port.postMessage({ type: COULD_NOT_SERIALIZE_ERROR });
  }
  return -4;
};

port.on('message', (message) => {
  if (message.type !== LOAD_SCRIPT) return;
  port.unref();
  const {
    argv,
    doEval,
    environmentData,
    filename,
    publicPort,
    workerData,
    mainThreadPort,
  } = message;
  process.argv[1] = doEval === 'classic' ? '[worker eval]' : filename;
  if (argv !== undefined) {
    for (const item of argv) process.argv.push(item);
  }
  const publicWorker = require('worker_threads');
  publicWorker.parentPort = publicPort;
  publicWorker.workerData = workerData;
  require('internal/worker').assignEnvironmentData(environmentData);
  require('internal/worker/messaging').setupMainThreadPort(mainThreadPort);
  port.postMessage({ type: UP_AND_RUNNING });
  host.workerRun(doEval, filename);
});

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
