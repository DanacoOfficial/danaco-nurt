// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bindings/node/src/channel.ts
// Responsibility:   Source file bindings/node/src/channel.ts.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

import type { NurtError } from "./errors.js";
import type { NurtEvent } from "./types.js";

/** Options of {@link Channel.call}. */
export interface CallHooks {
  /** Cancels the call when aborted. */
  readonly signal?: AbortSignal | undefined;
  /**
   * Keeps the call open when the signal is aborted: the request is sent if it
   * has not been, the server is asked to cancel it and the call ends with its
   * answer, which for a cancelled `run` is an error with the response that
   * carries `E_CANCELLED`.
   */
  readonly awaitCancel?: boolean | undefined;
  /** Called with the request identifier before the request is written. */
  readonly onSent?: ((id: number) => void) | undefined;
  /**
   * Receives the events of a `run` call. Only channels that do not carry the
   * request identifier of the events in notifications use it.
   */
  readonly onEvent?: ((event: NurtEvent) => void) | undefined;
}

/** Limits announced by the server in the result of `initialize`. */
export interface ConnectionLimits {
  /** Largest number of requests in progress. */
  readonly maxInFlight?: number | undefined;
  /** Largest request, in bytes. */
  readonly maxMessageBytes?: number | undefined;
}

/** Receivers of what a channel reports on its own. */
export interface ChannelEvents {
  /** Receives every notification of the server. */
  readonly onNotification: (method: string, params: unknown) => void;
  /** Called once when the channel ends, with the error given to the calls in progress. */
  readonly onClose: (error: NurtError) => void;
}

/**
 * Path of the calls between the client and an engine: the child process
 * (`Connection`) or the addon loaded into this process (`NativeChannel`).
 * Both speak the methods of `nurt-rpc/1`.
 */
export interface Channel {
  /** Whether the channel accepts calls. */
  readonly usable: boolean;
  /** Applies the limits announced by the server. */
  setLimits(limits: ConnectionLimits): void;
  /**
   * Calls a method and resolves with its result.
   *
   * @throws {NurtError} the failure of the call.
   */
  call(method: string, params: unknown, hooks?: CallHooks): Promise<unknown>;
  /** Closes the channel, waiting at most `graceMs` milliseconds for the engine to finish. */
  close(graceMs: number): Promise<void>;
  /** Ends the channel with an error and releases the engine. */
  terminate(error: NurtError): void;
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
