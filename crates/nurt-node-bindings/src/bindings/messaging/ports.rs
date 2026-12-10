// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/messaging/ports.rs
// Responsibility:   Message ports: the entangled pairs, the transport between threads, delivery on the event loop and the serialization of messages.
// Dependencies:     nurt_js, crate::bindings::builtins, crate::bindings::serdes, crate::environment, crate::errors, crate::loop_api
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Message ports.
//!
//! A port has two halves. [`PortShared`] is the half that every thread can
//! reach: the inbox of the port, the link to the entangled port and the loop
//! that owns the port at the moment. [`PortState`] is the half that belongs to
//! one runtime: the JavaScript object, the async handle of the event loop and
//! the flags `started` and `closing`.
//!
//! Posting a message serializes it with the `Serializer` of the `serdes`
//! binding (the V8 wire format), moves the contents of the transferred
//! `ArrayBuffer` objects out of the sender, shares the blocks of the
//! `SharedArrayBuffer` objects and hands the halves of the transferred ports to
//! the receiver. The message is appended to the inbox of the entangled port
//! and the loop that owns that port is woken through its async handle. The
//! receiving loop deserializes the message with the `Deserializer` and calls
//! the per-context function `emitMessage` with the port as the receiver.
//!
//! A port that a message carries is recognized by a transferable marker: the
//! serializer of the `serdes` binding writes only plain data, so the ports of
//! the transfer list are replaced by marker objects before serialization and
//! the markers are replaced by the new port objects after deserialization.
//! Ports that appear in a message without being in the transfer list are not
//! detected and are cloned as empty objects.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::{Rc, Weak as RcWeak};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

use nurt_js::{
    CallInfo, ClassSpec, ErrorKind, JsResult, MemberSpec, Persistent, PropertyKey, Scope, ScopeExt,
    ScriptOptions, SharedBlock, Thrown, Value, ValueKind, native_fn,
};

use crate::bindings::builtins;
use crate::bindings::fs::codec;
use crate::environment::Environment;
use crate::errors;
use crate::loop_api::{HandleCallback, HandleId, HandleKind, LoopCore, LoopRemote};

const PORT_CLASS_KEY: &str = "nurt.node.message_port.class";
const PENDING_KEY: &str = "nurt.node.message_port.pending";
const CODEC_KEY: &str = "nurt.node.message_port.codec";

/// The functions that encode and decode a message. They are the body of a
/// function with the parameters `Serializer`, `Deserializer`, `classOf`,
/// `isPort` and `DOMException`.
const CODEC_SOURCE: &str = r##"
'use strict';
const MARKER = '\u0000nurt.port';
const fail = (text) => new DOMException(text, 'DataCloneError');
const substitute = (input, indexOf, memory) => {
  if (input === null || typeof input !== 'object') return input;
  const index = indexOf.get(input);
  if (index !== undefined) return { [MARKER]: index };
  if (memory.has(input)) return memory.get(input);
  switch (classOf(input)) {
    case 'Array': {
      const output = new Array(input.length);
      memory.set(input, output);
      for (const key of Object.keys(input)) output[key] = substitute(input[key], indexOf, memory);
      return output;
    }
    case 'Plain':
    case 'Arguments': {
      const output = {};
      memory.set(input, output);
      for (const key of Object.keys(input)) output[key] = substitute(input[key], indexOf, memory);
      return output;
    }
    case 'Map': {
      const output = new Map();
      memory.set(input, output);
      for (const entry of [...Map.prototype.entries.call(input)]) {
        output.set(substitute(entry[0], indexOf, memory), substitute(entry[1], indexOf, memory));
      }
      return output;
    }
    case 'Set': {
      const output = new Set();
      memory.set(input, output);
      for (const item of [...Set.prototype.values.call(input)]) output.add(substitute(item, indexOf, memory));
      return output;
    }
    default:
      return input;
  }
};
const restore = (input, ports, memory) => {
  if (input === null || typeof input !== 'object') return input;
  if (memory.has(input)) return memory.get(input);
  memory.set(input, input);
  switch (classOf(input)) {
    case 'Array':
      for (let i = 0; i < input.length; i++) input[i] = restore(input[i], ports, memory);
      return input;
    case 'Plain': {
      if (Object.prototype.hasOwnProperty.call(input, MARKER)) {
        const port = ports[input[MARKER]];
        memory.set(input, port);
        return port;
      }
      for (const key of Object.keys(input)) input[key] = restore(input[key], ports, memory);
      return input;
    }
    case 'Map': {
      const entries = [...Map.prototype.entries.call(input)];
      Map.prototype.clear.call(input);
      for (const entry of entries) input.set(restore(entry[0], ports, memory), restore(entry[1], ports, memory));
      return input;
    }
    case 'Set': {
      const items = [...Set.prototype.values.call(input)];
      Set.prototype.clear.call(input);
      for (const item of items) input.add(restore(item, ports, memory));
      return input;
    }
    default:
      return input;
  }
};
const encode = (value, transferList) => {
  const buffers = [];
  const shared = [];
  const ports = [];
  const bufferIds = new Map();
  const portIndex = new Map();
  if (transferList !== undefined) {
    for (const item of transferList) {
      if (item === null || typeof item !== 'object') throw fail('Value not transferable');
      if (isPort(item)) {
        if (portIndex.has(item)) throw fail('Transfer list contains duplicate MessagePort');
        portIndex.set(item, ports.length);
        ports.push(item);
      } else if (classOf(item) === 'ArrayBuffer') {
        if (bufferIds.has(item)) {
          throw fail('ArrayBuffer at index ' + bufferIds.size + ' is a duplicate of an earlier ArrayBuffer.');
        }
        if (item.detached) throw fail('An ArrayBuffer is detached and could not be cloned.');
        bufferIds.set(item, buffers.length);
        buffers.push(item);
      } else {
        throw fail('Value not transferable');
      }
    }
  }
  const input = ports.length > 0 ? substitute(value, portIndex, new Map()) : value;
  const serializer = new Serializer();
  serializer._getDataCloneError = (message) => fail(message);
  serializer._getSharedArrayBufferId = (buffer) => {
    let index = shared.indexOf(buffer);
    if (index < 0) {
      index = shared.length;
      shared.push(buffer);
    }
    return buffers.length + index;
  };
  for (const entry of bufferIds) serializer.transferArrayBuffer(entry[1], entry[0]);
  serializer.writeHeader();
  serializer.writeValue(input);
  return { data: serializer.releaseBuffer(), buffers, shared, ports };
};
const decode = (data, buffers, shared, ports) => {
  const deserializer = new Deserializer(data);
  deserializer.readHeader();
  for (let i = 0; i < buffers.length; i++) deserializer.transferArrayBuffer(i, buffers[i]);
  for (let i = 0; i < shared.length; i++) deserializer.transferArrayBuffer(buffers.length + i, shared[i]);
  const value = deserializer.readValue();
  return ports.length > 0 ? restore(value, ports, new Map()) : value;
};
return { encode, decode };
"##;

/// A message in flight between two ports.
#[derive(Clone)]
pub struct Message {
    data: Vec<u8>,
    buffers: Vec<Vec<u8>>,
    shared: Vec<SharedBlock>,
    ports: Vec<Arc<PortShared>>,
}

/// What an inbox holds.
enum Event {
    Message(Message),
    Close,
}

/// The loop that owns a port: where the async handle of the port lives.
struct Owner {
    remote: LoopRemote,
    handle: HandleId,
    /// The token of the [`PortState`] that installed this owner.
    token: u64,
}

/// The source of the tokens that tell the owners of a port apart.
static NEXT_OWNER_TOKEN: AtomicU64 = AtomicU64::new(1);

/// The ports that a broadcast channel of one name connects.
struct Group {
    members: Mutex<Vec<Weak<PortShared>>>,
}

/// What a port is linked to.
enum Link {
    Unlinked,
    Peer(Weak<PortShared>),
    Group(Arc<Group>),
}

/// The half of a port that every thread can reach.
pub struct PortShared {
    inbox: Mutex<VecDeque<Event>>,
    owner: Mutex<Option<Owner>>,
    link: Mutex<Link>,
    closed: AtomicBool,
}

/// Locks the mutex, ignoring poisoning.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Returns the table of the groups of ports.
fn groups() -> &'static Mutex<HashMap<String, Arc<Group>>> {
    static GROUPS: OnceLock<Mutex<HashMap<String, Arc<Group>>>> = OnceLock::new();
    GROUPS.get_or_init(|| Mutex::new(HashMap::new()))
}

impl PortShared {
    /// Creates the shared state of a port with the link.
    fn new(link: Link) -> Arc<PortShared> {
        Arc::new(PortShared {
            inbox: Mutex::new(VecDeque::new()),
            owner: Mutex::new(None),
            link: Mutex::new(link),
            closed: AtomicBool::new(false),
        })
    }

    /// Two entangled ports.
    pub fn pair() -> (Arc<PortShared>, Arc<PortShared>) {
        let first = PortShared::new(Link::Unlinked);
        let second = PortShared::new(Link::Unlinked);
        *lock(&first.link) = Link::Peer(Arc::downgrade(&second));
        *lock(&second.link) = Link::Peer(Arc::downgrade(&first));
        (first, second)
    }

    /// A port of the broadcast channel `name`.
    fn broadcast(name: &str) -> Arc<PortShared> {
        let group = lock(groups())
            .entry(name.to_owned())
            .or_insert_with(|| Arc::new(Group { members: Mutex::new(Vec::new()) }))
            .clone();
        let port = PortShared::new(Link::Group(group.clone()));
        lock(&group.members).push(Arc::downgrade(&port));
        port
    }

    /// Notifies the owner that an event arrived.
    fn notify(&self) {
        if let Some(owner) = lock(&self.owner).as_ref() {
            owner.remote.send_async(owner.handle);
        }
    }

    /// Pushes the event to the inbox and notifies the owner.
    fn push(&self, event: Event) {
        lock(&self.inbox).push_back(event);
        self.notify();
    }

    /// Pops the oldest event from the inbox.
    fn pop(&self) -> Option<Event> {
        lock(&self.inbox).pop_front()
    }

    /// Reports whether the inbox has events.
    fn has_events(&self) -> bool {
        !lock(&self.inbox).is_empty()
    }

    /// Appends a message to the inbox of the entangled port, or to the inboxes
    /// of the other ports of a broadcast channel.
    fn post(self: &Arc<PortShared>, message: Message) {
        let targets: Vec<Arc<PortShared>> = match &*lock(&self.link) {
            Link::Unlinked => Vec::new(),
            Link::Peer(peer) => peer.upgrade().into_iter().collect(),
            Link::Group(group) => lock(&group.members)
                .iter()
                .filter_map(Weak::upgrade)
                .filter(|member| !Arc::ptr_eq(member, self))
                .collect(),
        };
        for target in targets {
            if !target.closed.load(Ordering::SeqCst) {
                target.push(Event::Message(message.clone()));
            }
        }
    }

    /// Marks this half closed and tells the entangled port.
    pub fn close_link(self: &Arc<PortShared>) {
        self.closed.store(true, Ordering::SeqCst);
        let link = std::mem::replace(&mut *lock(&self.link), Link::Unlinked);
        match link {
            Link::Unlinked => {}
            Link::Peer(peer) => {
                if let Some(peer) = peer.upgrade() {
                    peer.push(Event::Close);
                }
            }
            Link::Group(group) => {
                lock(&group.members).retain(|member| {
                    member.upgrade().is_some_and(|member| !Arc::ptr_eq(&member, self))
                });
            }
        }
    }
}

/// The half of a port that belongs to one runtime.
pub struct PortState {
    shared: Arc<PortShared>,
    /// The token of the owner that this half installed on the shared half.
    token: u64,
    object: Cell<Option<Persistent>>,
    handle: Cell<Option<HandleId>>,
    started: Cell<bool>,
    closing: Cell<bool>,
    core: Rc<dyn LoopCore>,
}

thread_local! {
    /// The open ports of this thread, closed when the thread ends.
    static OPEN: RefCell<Vec<RcWeak<PortState>>> = const { RefCell::new(Vec::new()) };
}

/// Closes the ports that this thread still has open and tells their peers; the
/// host calls it when a worker thread ends.
pub fn shutdown_thread() {
    let open = OPEN.with(|open| std::mem::take(&mut *open.borrow_mut()));
    for state in open.into_iter().filter_map(|state| state.upgrade()) {
        if !state.closing.get() {
            state.shared.close_link();
        }
    }
}

/// The slot through which a native caller hands a port to the constructor.
struct Pending {
    slot: RefCell<Option<Arc<PortShared>>>,
}

/// The class of the ports of the runtime.
struct PortClass {
    class: Persistent,
}

/// The functions of the codec of the runtime.
struct Codec {
    encode: Persistent,
    decode: Persistent,
}

/// Returns the port that the value wraps, if it wraps one.
fn wrapped_port(scope: &mut dyn Scope, value: Value) -> JsResult<Option<Rc<PortState>>> {
    if !matches!(scope.kind(value), ValueKind::Object | ValueKind::Function) {
        return Ok(None);
    }
    Ok(scope.wrapped(value)?.and_then(|data| data.downcast::<PortState>().ok()))
}

/// Returns the port of the call.
fn this_port(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Rc<PortState>> {
    wrapped_port(scope, call.this)?.ok_or_else(|| errors::invalid_this("MessagePort"))
}

/// Builds the error of an invalid construction.
fn construct_invalid() -> Thrown {
    errors::node_error(
        ErrorKind::TypeError,
        "ERR_CONSTRUCT_CALL_INVALID",
        "Constructor cannot be called",
    )
}

/// Builds the error of a value that cannot be cloned.
fn data_clone_error(scope: &mut dyn Scope, message: &str) -> Thrown {
    match builtins::per_context_export(scope, "DOMException").and_then(|class| {
        let text = scope.string(message)?;
        let name = scope.string("DataCloneError")?;
        scope.construct(class, &[text, name])
    }) {
        Ok(error) => Thrown::Value(error),
        Err(other) => other,
    }
}

/// The symbol of the per-isolate table with the given name.
fn isolate_symbol(scope: &mut dyn Scope, name: &str) -> JsResult<Value> {
    let table = builtins::per_isolate_symbols(scope)?;
    scope.get_named(table, name)
}

/// Returns the pair of the serializer and the deserializer.
fn codec(scope: &mut dyn Scope) -> JsResult<(Value, Value)> {
    if let Some(known) = scope.host_data_as::<Codec>(CODEC_KEY)
        && let (Some(encode), Some(decode)) =
            (scope.persistent_get(known.encode), scope.persistent_get(known.decode))
    {
        return Ok((encode, decode));
    }
    let environment = Environment::from_scope(scope)?;
    let serdes = crate::internal_binding(scope, &environment, "serdes")?;
    let serializer = scope.get_named(serdes, "Serializer")?;
    let deserializer = scope.get_named(serdes, "Deserializer")?;
    let class_of = scope.function_from("classOf", 1, |scope, call| {
        let value = call.arg(scope, 0);
        let class = scope.object_class(value);
        scope.string(super::class_name(class))
    })?;
    let is_port = scope.function_from("isPort", 1, |scope, call| {
        let value = call.arg(scope, 0);
        let found = wrapped_port(scope, value)?.is_some();
        Ok(scope.boolean(found))
    })?;
    let dom_exception = builtins::per_context_export(scope, "DOMException")?;
    let factory = scope.compile_function(
        &["Serializer", "Deserializer", "classOf", "isPort", "DOMException"],
        CODEC_SOURCE,
        &ScriptOptions::new("node:internal/nurt/message_codec").strict(),
    )?;
    let receiver = scope.undefined();
    let functions = scope.call(
        factory,
        receiver,
        &[serializer, deserializer, class_of, is_port, dom_exception],
    )?;
    let encode = scope.get_named(functions, "encode")?;
    let decode = scope.get_named(functions, "decode")?;
    let held = Codec { encode: scope.persist(encode, 1)?, decode: scope.persist(decode, 1)? };
    scope.store_host_data(CODEC_KEY, held);
    Ok((encode, decode))
}

/// Serializes `value` for the entangled port; the contents of the transferred
/// buffers leave the sender and the transferred ports are detached from it.
fn encode_message(
    scope: &mut dyn Scope,
    source: &Rc<PortState>,
    value: Value,
    transfer: Value,
) -> JsResult<Message> {
    let (encode, _) = codec(scope)?;
    let receiver = scope.undefined();
    let encoded = scope.call(encode, receiver, &[value, transfer])?;
    let data_value = scope.get_named(encoded, "data")?;
    let mut data = Vec::new();
    scope.with_bytes(data_value, &mut |bytes: &mut [u8]| data.extend_from_slice(bytes));
    let mut ports = Vec::new();
    let port_list = scope.get_named(encoded, "ports")?;
    for index in 0..scope.array_length(port_list)? {
        let port = scope.get(port_list, PropertyKey::Index(index))?;
        let Some(state) = wrapped_port(scope, port)? else {
            return Err(data_clone_error(scope, "Value not transferable"));
        };
        if Arc::ptr_eq(&state.shared, &source.shared) {
            return Err(data_clone_error(scope, "Transfer list contains source port"));
        }
        ports.push(state);
    }
    let mut shared = Vec::new();
    let shared_list = scope.get_named(encoded, "shared")?;
    for index in 0..scope.array_length(shared_list)? {
        let buffer = scope.get(shared_list, PropertyKey::Index(index))?;
        match scope.shared_block(buffer) {
            Some(block) => shared.push(block),
            None => return Err(data_clone_error(scope, "Value not transferable")),
        }
    }
    let mut buffers = Vec::new();
    let buffer_list = scope.get_named(encoded, "buffers")?;
    for index in 0..scope.array_length(buffer_list)? {
        let buffer = scope.get(buffer_list, PropertyKey::Index(index))?;
        let mut bytes = Vec::new();
        scope.with_bytes(buffer, &mut |view: &mut [u8]| bytes.extend_from_slice(view));
        scope.detach_array_buffer(buffer)?;
        buffers.push(bytes);
    }
    let mut carried = Vec::with_capacity(ports.len());
    for state in ports {
        carried.push(state.shared.clone());
        detach(scope, &state);
    }
    Ok(Message { data, buffers, shared, ports: carried })
}

/// Rebuilds the value of a message in this runtime and the ports that it
/// carried.
fn decode_message(scope: &mut dyn Scope, message: Message) -> JsResult<(Value, Value)> {
    let (_, decode) = codec(scope)?;
    let data = codec::make_buffer(scope, message.data)?;
    let mut buffers = Vec::with_capacity(message.buffers.len());
    for bytes in message.buffers {
        buffers.push(scope.new_array_buffer_from_vec(bytes)?);
    }
    let buffers = scope.new_array_from(&buffers)?;
    let mut shared = Vec::with_capacity(message.shared.len());
    for block in &message.shared {
        shared.push(scope.new_shared_array_buffer(block)?);
    }
    let shared = scope.new_array_from(&shared)?;
    let mut ports = Vec::with_capacity(message.ports.len());
    for port in message.ports {
        ports.push(new_port(scope, port)?);
    }
    let ports = scope.new_array_from(&ports)?;
    let receiver = scope.undefined();
    let value = scope.call(decode, receiver, &[data, buffers, shared, ports])?;
    Ok((value, ports))
}

/// Creates the JavaScript object of a port in this runtime and makes this
/// runtime its owner.
pub fn new_port(scope: &mut dyn Scope, shared: Arc<PortShared>) -> JsResult<Value> {
    let Some(class) = scope.host_data_as::<PortClass>(PORT_CLASS_KEY) else {
        return Err(errors::invalid_state("the class MessagePort was not registered"));
    };
    let Some(constructor) = scope.persistent_get(class.class) else {
        return Err(errors::invalid_state("the class MessagePort was released"));
    };
    let Some(pending) = scope.host_data_as::<Pending>(PENDING_KEY) else {
        return Err(errors::invalid_state("the class MessagePort was not registered"));
    };
    *pending.slot.borrow_mut() = Some(shared);
    let result = scope.construct(constructor, &[]);
    pending.slot.borrow_mut().take();
    result
}

/// Constructs a message port.
fn port_construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let shared = scope
        .host_data_as::<Pending>(PENDING_KEY)
        .and_then(|pending| pending.slot.borrow_mut().take())
        .ok_or_else(construct_invalid)?;
    let environment = Environment::from_scope(scope)?;
    let core = environment.loop_core().clone();
    let token = NEXT_OWNER_TOKEN.fetch_add(1, Ordering::Relaxed);
    let state = Rc::new(PortState {
        shared: shared.clone(),
        token,
        object: Cell::new(None),
        handle: Cell::new(None),
        started: Cell::new(false),
        closing: Cell::new(false),
        core: core.clone(),
    });
    let weak = Rc::downgrade(&state);
    let callback: HandleCallback = Rc::new(move |scope: &mut dyn Scope| match weak.upgrade() {
        Some(state) => deliver(scope, &state, false),
        None => Ok(()),
    });
    let handle = core.create_handle(HandleKind::Async, callback);
    state.handle.set(Some(handle));
    *lock(&shared.owner) = Some(Owner { remote: core.remote(), handle, token });
    let kept = scope.persist(call.this, 1)?;
    state.object.set(Some(kept));
    scope.wrap(call.this, state.clone())?;
    OPEN.with(|open| open.borrow_mut().push(Rc::downgrade(&state)));
    let symbol = isolate_symbol(scope, "oninit")?;
    let init = scope.get(call.this, PropertyKey::Value(symbol))?;
    if scope.is_callable(init) {
        scope.call(init, call.this, &[])?;
    }
    if shared.has_events() {
        shared.notify();
    }
    Ok(call.this)
}

/// Delivers the queued events of a port. `force` delivers also when the port
/// is not started, as `drainMessagePort` does.
fn deliver(scope: &mut dyn Scope, state: &Rc<PortState>, force: bool) -> JsResult<()> {
    loop {
        if state.closing.get() || (!force && !state.started.get()) {
            return Ok(());
        }
        match state.shared.pop() {
            None => return Ok(()),
            Some(Event::Close) => return close_port(scope, state, false),
            Some(Event::Message(message)) => {
                if let Err(failure) = emit(scope, state, message) {
                    if state.shared.has_events() {
                        state.shared.notify();
                    }
                    return Err(failure);
                }
            }
        }
    }
}

/// Emits the message on the port.
fn emit(scope: &mut dyn Scope, state: &Rc<PortState>, message: Message) -> JsResult<()> {
    let Some(port) = state.object.get().and_then(|kept| scope.persistent_get(kept)) else {
        return Ok(());
    };
    let emit = builtins::per_context_export(scope, "emitMessage")?;
    let (data, ports, kind) = match decode_message(scope, message) {
        Ok((value, ports)) => (value, ports, "message"),
        Err(Thrown::Value(error)) => (error, scope.new_array()?, "messageerror"),
        Err(other) => return Err(other),
    };
    let kind = scope.string(kind)?;
    scope.call(emit, port, &[data, ports, kind])?;
    Ok(())
}

/// Closes a port. With `notify` the entangled port learns of the close.
fn close_port(scope: &mut dyn Scope, state: &Rc<PortState>, notify: bool) -> JsResult<()> {
    let _ = scope;
    if state.closing.replace(true) {
        return Ok(());
    }
    if notify {
        state.shared.close_link();
    } else {
        state.shared.closed.store(true, Ordering::SeqCst);
    }
    if let Some(handle) = state.handle.take() {
        let finishing = state.clone();
        state.core.handle_close(
            handle,
            Some(Box::new(move |scope: &mut dyn Scope| finish_close(scope, &finishing, true))),
        );
    }
    Ok(())
}

/// Detaches a transferred port from this runtime without telling its peer.
fn detach(scope: &mut dyn Scope, state: &Rc<PortState>) {
    let _ = scope;
    if state.closing.replace(true) {
        return;
    }
    release_owner(state);
    if let Some(handle) = state.handle.take() {
        let finishing = state.clone();
        state.core.handle_close(
            handle,
            Some(Box::new(move |scope: &mut dyn Scope| finish_close(scope, &finishing, false))),
        );
    }
}

/// Clears the owner of the shared half when this half installed it. A port
/// transferred to another thread gets a new owner there, possibly before the
/// handle of the old half is closed here; that owner must stay.
fn release_owner(state: &PortState) {
    let mut owner = lock(&state.shared.owner);
    if owner.as_ref().is_some_and(|owner| owner.token == state.token) {
        *owner = None;
    }
}

/// Runs after the async handle of a port was closed.
fn finish_close(scope: &mut dyn Scope, state: &Rc<PortState>, event: bool) -> JsResult<()> {
    let Some(kept) = state.object.take() else {
        return Ok(());
    };
    let Some(port) = scope.persistent_get(kept) else {
        return Ok(());
    };
    scope.persistent_delete(kept);
    release_owner(state);
    if event {
        let symbol = isolate_symbol(scope, "handle_onclose")?;
        let onclose = scope.get(port, PropertyKey::Value(symbol))?;
        if scope.is_callable(onclose) {
            scope.call(onclose, port, &[])?;
        }
    }
    Ok(())
}

/// Posts a message to the port.
fn post_message(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_port(scope, call)?;
    if call.is_empty() {
        return Err(errors::missing_args(&["value"]));
    }
    let value = call.arg(scope, 0);
    let mut transfer = call.arg(scope, 1);
    if matches!(scope.kind(transfer), ValueKind::Object) && !scope.is_array(transfer) {
        transfer = scope.get_named(transfer, "transfer")?;
    }
    if !matches!(scope.kind(transfer), ValueKind::Undefined | ValueKind::Null) && !scope.is_array(transfer)
    {
        let received = errors::describe_received(scope, transfer);
        return Err(errors::invalid_arg_value(
            "transferList",
            Some("must be an Array or an object with a transfer Array"),
            &received,
        ));
    }
    if scope.kind(transfer) == ValueKind::Null {
        transfer = scope.undefined();
    }
    if state.closing.get() {
        return Ok(scope.undefined());
    }
    let message = encode_message(scope, &state, value, transfer)?;
    state.shared.post(message);
    Ok(scope.boolean(true))
}

/// Starts the delivery of messages.
fn start(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_port(scope, call)?;
    if !state.closing.get() {
        state.started.set(true);
        if state.shared.has_events() {
            state.shared.notify();
        }
    }
    Ok(scope.undefined())
}

/// Closes the port.
fn close(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_port(scope, call)?;
    close_port(scope, &state, true)?;
    Ok(scope.undefined())
}

/// Keeps the loop alive while the port is open.
fn ref_port(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_port(scope, call)?;
    if let Some(handle) = state.handle.get() {
        state.core.handle_ref(handle);
    }
    Ok(scope.undefined())
}

/// Lets the loop exit while the port is open.
fn unref_port(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_port(scope, call)?;
    if let Some(handle) = state.handle.get() {
        state.core.handle_unref(handle);
    }
    Ok(scope.undefined())
}

/// Reports whether the port keeps the loop alive.
fn has_ref(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_port(scope, call)?;
    match state.handle.get() {
        Some(handle) => {
            let referenced = state.core.handle_has_ref(handle);
            Ok(scope.boolean(referenced))
        }
        None => Ok(scope.undefined()),
    }
}

/// Constructs a message channel.
fn channel_construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    if !call.is_construct_call() {
        return Err(errors::node_error(
            ErrorKind::TypeError,
            "ERR_CONSTRUCT_CALL_REQUIRED",
            "Cannot call constructor without `new`",
        ));
    }
    let (first, second) = PortShared::pair();
    let port1 = new_port(scope, first)?;
    let port2 = new_port(scope, second)?;
    scope.set_named(call.this, "port1", port1)?;
    scope.set_named(call.this, "port2", port2)?;
    Ok(call.this)
}

/// Returns the port argument of the call.
fn port_argument(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Rc<PortState>> {
    let value = call.arg(scope, 0);
    match wrapped_port(scope, value)? {
        Some(state) => Ok(state),
        None => Err(errors::invalid_arg_type(scope, "port", &["MessagePort"], value)),
    }
}

/// Receives a message on the port.
fn receive_message_on_port(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = port_argument(scope, call)?;
    let next = {
        let mut inbox = lock(&state.shared.inbox);
        match inbox.front() {
            Some(Event::Message(_)) => inbox.pop_front(),
            _ => None,
        }
    };
    match next {
        Some(Event::Message(message)) => Ok(decode_message(scope, message)?.0),
        _ => isolate_symbol(scope, "no_message_symbol"),
    }
}

/// Drains the messages of the port.
fn drain_message_port(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = port_argument(scope, call)?;
    deliver(scope, &state, true)?;
    Ok(scope.undefined())
}

/// Stops the message port.
fn stop_message_port(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = port_argument(scope, call)?;
    state.started.set(false);
    Ok(scope.undefined())
}

/// Checks that the value is a message port.
fn check_message_port(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let found = wrapped_port(scope, value)?.is_some();
    Ok(scope.boolean(found))
}

/// Moves the message port to the context.
fn move_message_port_to_context(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let _ = port_argument(scope, call)?;
    Ok(call.arg(scope, 0))
}

/// Returns the port of the broadcast channel with the name.
fn broadcast_channel(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    new_port(scope, PortShared::broadcast(&name))
}

/// Defines the classes `MessageChannel` and `MessagePort` and the functions of
/// the binding that work on ports.
pub fn register(scope: &mut dyn Scope, exports: Value) -> JsResult<()> {
    let port_class = scope.new_class(
        ClassSpec::new("MessagePort", 0, native_fn(port_construct))
            .with_member(MemberSpec::method("postMessage", native_fn(post_message)))
            .with_member(MemberSpec::method("start", native_fn(start)))
            .with_member(MemberSpec::method("close", native_fn(close)))
            .with_member(MemberSpec::method("drain", native_fn(drain_message_port)))
            .with_member(MemberSpec::method("ref", native_fn(ref_port)))
            .with_member(MemberSpec::method("unref", native_fn(unref_port)))
            .with_member(MemberSpec::method("hasRef", native_fn(has_ref))),
    )?;
    let class = scope.persist(port_class, 1)?;
    scope.store_host_data(PORT_CLASS_KEY, PortClass { class });
    scope.store_host_data(PENDING_KEY, Pending { slot: RefCell::new(None) });
    scope.set_named(exports, "MessagePort", port_class)?;
    let channel_class = scope.new_class(ClassSpec::new("MessageChannel", 0, native_fn(channel_construct)))?;
    scope.set_named(exports, "MessageChannel", channel_class)?;
    scope.set_method(exports, "broadcastChannel", 1, broadcast_channel)?;
    scope.set_method(exports, "drainMessagePort", 1, drain_message_port)?;
    scope.set_method(exports, "moveMessagePortToContext", 2, move_message_port_to_context)?;
    scope.set_method(exports, "receiveMessageOnPort", 1, receive_message_on_port)?;
    scope.set_method(exports, "stopMessagePort", 1, stop_message_port)?;
    scope.set_method(exports, "checkMessagePort", 1, check_message_port)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a message of the text for the tests.
    fn message(text: &str) -> Message {
        Message {
            data: text.as_bytes().to_vec(),
            buffers: Vec::new(),
            shared: Vec::new(),
            ports: Vec::new(),
        }
    }

    /// Covers the case: a message reaches the entangled port.
    #[test]
    fn a_message_reaches_the_entangled_port() {
        let (first, second) = PortShared::pair();
        first.post(message("hello"));
        assert!(!first.has_events());
        match second.pop() {
            Some(Event::Message(received)) => assert_eq!(received.data, b"hello"),
            _ => panic!("the message did not arrive"),
        }
    }

    /// Covers the case: closing a port tells its peer after the messages.
    #[test]
    fn closing_a_port_tells_its_peer_after_the_messages() {
        let (first, second) = PortShared::pair();
        first.post(message("last"));
        first.close_link();
        assert!(matches!(second.pop(), Some(Event::Message(_))));
        assert!(matches!(second.pop(), Some(Event::Close)));
        second.post(message("late"));
        assert!(!first.has_events());
    }

    /// Covers the case: a broadcast reaches the other ports of the group only.
    #[test]
    fn a_broadcast_reaches_the_other_ports_of_the_group_only() {
        let sender = PortShared::broadcast("ports-test-group");
        let first = PortShared::broadcast("ports-test-group");
        let second = PortShared::broadcast("ports-test-group");
        sender.post(message("all"));
        assert!(!sender.has_events());
        assert!(first.has_events());
        assert!(second.has_events());
        second.close_link();
        sender.post(message("again"));
        assert!(first.has_events());
        assert_eq!(lock(&second.inbox).len(), 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
