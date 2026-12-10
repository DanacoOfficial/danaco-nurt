// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::io
// Responsibility:   Streams, text readers and writers, binary readers and writers.
// Dependencies:     nurt-ps-runtime, parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.IO` streams and text readers and writers.
//!
//! A `FileStream` keeps the whole file in memory: reads see the content at
//! the time the stream was opened, writes reach the file when the stream is
//! flushed or closed. A flush through [`CallContext`] goes through the
//! system gateway; a flush from `Dispose` called by the runtime has no
//! context and writes with `std::fs`.

use std::path::PathBuf;

use nurt_ps_runtime::context::{CallContext, HostStream};
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{Value, arg};
use parking_lot::Mutex;

use crate::base::{BclObject, BclType, MemberResult, Module, ValueResult, defs, make, state_of};
use crate::enums::{FILE_ACCESS, FILE_MODE, SEEK_ORIGIN};
use crate::files::{read_file_bytes, write_file};
use crate::sys::{console_text, newline};
use crate::text::{EncData, encoding_arg};
use crate::util::{
    arg_null, arg_range, byte_array, enum_arg, format_error, from_u16, fs_path, io_error,
    no_overload, plain_i128, text_arg, to_bool, to_bytes, to_f64, to_i64, to_usize, u16s,
};

/// A backing file of a stream.
pub(crate) struct FileBack {
    pub(crate) path: PathBuf,
    pub(crate) dirty: bool,
}

/// State of a stream.
pub(crate) struct StreamInner {
    pub(crate) bytes: Vec<u8>,
    pub(crate) pos: usize,
    pub(crate) closed: bool,
    pub(crate) can_read: bool,
    pub(crate) can_write: bool,
    pub(crate) fixed: bool,
    pub(crate) file: Option<FileBack>,
}

/// A stream object.
pub(crate) struct StreamData(pub(crate) Mutex<StreamInner>);

/// Builds the error that reports that the stream is closed.
fn closed_error() -> RuntimeError {
    RuntimeError::new(
        "System.ObjectDisposedException",
        "Cannot access a closed file.",
    )
}

impl StreamInner {
    /// Writes the buffered data to the file, optionally with the call context.
    fn flush_with(&mut self, cx: Option<&mut dyn CallContext>) -> Result<(), RuntimeError> {
        let Some(file) = &mut self.file else {
            return Ok(());
        };
        if !file.dirty {
            return Ok(());
        }
        match cx {
            Some(cx) => write_file(cx, &file.path, &self.bytes, false)?,
            None => {
                std::fs::write(&file.path, &self.bytes)
                    .map_err(|e| io_error(&e, &file.path.to_string_lossy(), false))?;
            }
        }
        file.dirty = false;
        Ok(())
    }

    /// Reads up to the given number of bytes and advances the position.
    fn read_into(&mut self, count: usize) -> Vec<u8> {
        let end = (self.pos + count).min(self.bytes.len());
        let out = self
            .bytes
            .get(self.pos.min(end)..end)
            .unwrap_or_default()
            .to_vec();
        self.pos = end;
        out
    }

    /// Writes the bytes at the current position.
    fn write_bytes(&mut self, data: &[u8]) -> Result<(), RuntimeError> {
        if !self.can_write {
            return Err(RuntimeError::new(
                "System.NotSupportedException",
                "Stream does not support writing.",
            ));
        }
        if self.fixed && self.pos + data.len() > self.bytes.len() {
            return Err(RuntimeError::new(
                "System.NotSupportedException",
                "Memory stream is not expandable.",
            ));
        }
        if self.pos > self.bytes.len() {
            self.bytes.resize(self.pos, 0);
        }
        let end = self.pos + data.len();
        if end > self.bytes.len() {
            self.bytes.resize(end, 0);
        }
        if let Some(target) = self.bytes.get_mut(self.pos..end) {
            target.copy_from_slice(data);
        }
        self.pos = end;
        if let Some(file) = &mut self.file {
            file.dirty = true;
        }
        Ok(())
    }
}

/// A new `MemoryStream`.
pub(crate) fn memory_stream(bytes: Vec<u8>, writable: bool, fixed: bool) -> ValueResult {
    make(
        "System.IO.MemoryStream",
        StreamData(Mutex::new(StreamInner {
            bytes,
            pos: 0,
            closed: false,
            can_read: true,
            can_write: writable,
            fixed,
            file: None,
        })),
    )
}

/// Opens a `FileStream`.
pub(crate) fn open_file_stream(
    cx: &mut dyn CallContext,
    path_text: &str,
    mode: i128,
    access: i128,
) -> ValueResult {
    let path = fs_path(cx, path_text);
    let shown = path.to_string_lossy().into_owned();
    let exists = path.is_file();
    if path.is_dir() {
        return Err(RuntimeError::new(
            "System.UnauthorizedAccessException",
            format!("Access to the path '{shown}' is denied."),
        ));
    }
    let can_read = access & 1 != 0;
    let can_write = access & 2 != 0;
    let load = |p: &PathBuf| -> Result<Vec<u8>, RuntimeError> { read_file_bytes(p) };
    let (bytes, dirty, pos_end) = match mode {
        1 => {
            if exists {
                return Err(RuntimeError::new(
                    "System.IO.IOException",
                    format!("The file '{shown}' already exists."),
                ));
            }
            (Vec::new(), true, false)
        }
        2 => (Vec::new(), true, false),
        3 => {
            if !exists {
                return Err(io_error(
                    &std::io::Error::from(std::io::ErrorKind::NotFound),
                    &shown,
                    false,
                ));
            }
            (load(&path)?, false, false)
        }
        4 => {
            if exists {
                (load(&path)?, false, false)
            } else {
                (Vec::new(), true, false)
            }
        }
        5 => {
            if !exists {
                return Err(io_error(
                    &std::io::Error::from(std::io::ErrorKind::NotFound),
                    &shown,
                    false,
                ));
            }
            (Vec::new(), true, false)
        }
        6 => {
            if exists {
                (load(&path)?, false, true)
            } else {
                (Vec::new(), true, false)
            }
        }
        _ => return Err(arg_range("mode")),
    };
    let mut inner = StreamInner {
        pos: if pos_end { bytes.len() } else { 0 },
        bytes,
        closed: false,
        can_read,
        can_write,
        fixed: false,
        file: Some(FileBack { path, dirty }),
    };
    if dirty && can_write {
        inner.flush_with(Some(cx))?;
    }
    make("System.IO.FileStream", StreamData(Mutex::new(inner)))
}

/// Returns the stream data held by the value.
fn stream_of(value: &Value) -> Option<&StreamData> {
    state_of::<StreamData>(value)
}

/// Reads the buffer, the offset and the count from the arguments.
fn read_buffer_args(
    cx: &mut dyn CallContext,
    args: &[Value],
) -> Result<(Value, usize, usize), RuntimeError> {
    let (Some(first @ Value::Array(array)), Some(offset_arg), Some(count_arg)) =
        (args.first(), args.get(1), args.get(2))
    else {
        return Err(arg_null("buffer"));
    };
    let offset = to_usize(cx, offset_arg, "offset")?;
    let count = to_usize(cx, count_arg, "count")?;
    if offset + count > array.len() {
        return Err(RuntimeError::argument(
            "Offset and length were out of bounds for the array or count is greater than the number of elements from index to the end of the source collection.",
        ));
    }
    Ok((first.clone(), offset, count))
}

/// `FileStream` and `MemoryStream`.
pub(crate) struct StreamModule;

impl Module for StreamModule {
    /// Constructs the stream of the type from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        if ty.entry.name == "System.IO.MemoryStream" {
            return match args {
                [] => memory_stream(Vec::new(), true, false),
                [array @ Value::Array(_)] => {
                    let bytes = to_bytes(cx, array)?;
                    memory_stream(bytes, true, true)
                }
                [array @ Value::Array(_), writable, ..] => {
                    let bytes = to_bytes(cx, array)?;
                    let w = to_bool(cx, writable);
                    memory_stream(bytes, w, true)
                }
                [capacity] => {
                    if to_i64(cx, capacity)? < 0 {
                        return Err(arg_range("capacity"));
                    }
                    memory_stream(Vec::new(), true, false)
                }
                _ => Err(crate::util::no_ctor("System.IO.MemoryStream")),
            };
        }
        match args {
            [path, mode] | [path, mode, _] | [path, mode, _, _] => {
                let mode_n = enum_arg(mode, FILE_MODE).ok_or_else(|| arg_range("mode"))?;
                let access = match args.get(2) {
                    Some(a) => enum_arg(a, FILE_ACCESS).ok_or_else(|| arg_range("access"))?,
                    None => {
                        if mode_n == 6 {
                            2
                        } else {
                            3
                        }
                    }
                };
                let text = text_arg(cx, path);
                open_file_stream(cx, &text, mode_n, access)
            }
            _ => Err(crate::util::no_ctor("System.IO.FileStream")),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(s) = obj.data::<StreamData>() else {
            return Ok(None);
        };
        let g = s.0.lock();
        Ok(Some(match name {
            "length" => {
                if g.closed {
                    return Err(closed_error());
                }
                Value::Int64(num_traits::AsPrimitive::<i64>::as_(g.bytes.len()))
            }
            "position" => {
                if g.closed {
                    return Err(closed_error());
                }
                Value::Int64(num_traits::AsPrimitive::<i64>::as_(g.pos))
            }
            "canread" => Value::Bool(g.can_read && !g.closed),
            "canwrite" => Value::Bool(g.can_write && !g.closed),
            "canseek" => Value::Bool(!g.closed),
            "cantimeout" => Value::Bool(false),
            "capacity" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(g.bytes.capacity())),
            "name" => match &g.file {
                Some(f) => Value::string(f.path.to_string_lossy().into_owned()),
                None => return Ok(None),
            },
            "isasync" => Value::Bool(false),
            _ => return Ok(None),
        }))
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(s) = obj.data::<StreamData>() else {
            return Ok(false);
        };
        match name {
            "position" => {
                let p = to_i64(cx, &value)?;
                let mut g = s.0.lock();
                if g.closed {
                    return Err(closed_error());
                }
                g.pos = usize::try_from(p).map_err(|_| arg_range("value"))?;
                Ok(true)
            }
            "length" => {
                let n = to_usize(cx, &value, "value")?;
                let mut g = s.0.lock();
                g.bytes.resize(n, 0);
                if let Some(f) = &mut g.file {
                    f.dirty = true;
                }
                Ok(true)
            }
            "capacity" => Ok(true),
            _ => Ok(false),
        }
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(s) = obj.data::<StreamData>() else {
            return Ok(None);
        };
        let check = |g: &StreamInner| -> Result<(), RuntimeError> {
            if g.closed {
                Err(closed_error())
            } else {
                Ok(())
            }
        };
        match (name, args.len()) {
            ("read", 3) => {
                let (buffer, offset, count) = read_buffer_args(cx, args)?;
                let mut g = s.0.lock();
                check(&g)?;
                if !g.can_read {
                    return Err(RuntimeError::new(
                        "System.NotSupportedException",
                        "Stream does not support reading.",
                    ));
                }
                let data = g.read_into(count);
                if let Value::Array(array) = &buffer {
                    let mut slots = array.items.write();
                    for (slot, b) in slots
                        .get_mut(offset..)
                        .unwrap_or_default()
                        .iter_mut()
                        .zip(&data)
                    {
                        *slot = Value::Byte(*b);
                    }
                }
                Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    data.len(),
                ))))
            }
            ("readbyte", 0) => {
                let mut g = s.0.lock();
                check(&g)?;
                let data = g.read_into(1);
                Ok(Some(Value::Int32(
                    data.first().map_or(-1, |b| i32::from(*b)),
                )))
            }
            ("write", 3) => {
                let (buffer, offset, count) = read_buffer_args(cx, args)?;
                let bytes = to_bytes(cx, &buffer)?;
                let mut g = s.0.lock();
                check(&g)?;
                g.write_bytes(bytes.get(offset..offset + count).unwrap_or_default())?;
                Ok(Some(Value::AutomationNull))
            }
            ("writebyte", 1) => {
                let b = u8::try_from(to_i64(cx, &arg(args, 0))?)
                    .map_err(|_| crate::util::overflow("Byte"))?;
                let mut g = s.0.lock();
                check(&g)?;
                g.write_bytes(&[b])?;
                Ok(Some(Value::AutomationNull))
            }
            ("seek", 2) => {
                let offset = to_i64(cx, &arg(args, 0))?;
                let origin =
                    enum_arg(&arg(args, 1), SEEK_ORIGIN).ok_or_else(|| arg_range("origin"))?;
                let mut g = s.0.lock();
                check(&g)?;
                let base = match origin {
                    0 => 0i64,
                    1 => num_traits::AsPrimitive::<i64>::as_(g.pos),
                    _ => num_traits::AsPrimitive::<i64>::as_(g.bytes.len()),
                };
                let target = base + offset;
                if target < 0 {
                    return Err(RuntimeError::new(
                        "System.IO.IOException",
                        "An attempt was made to move the position before the beginning of the stream.",
                    ));
                }
                g.pos = num_traits::AsPrimitive::<usize>::as_(target);
                Ok(Some(Value::Int64(target)))
            }
            ("setlength", 1) => {
                let n = to_usize(cx, &arg(args, 0), "value")?;
                let mut g = s.0.lock();
                check(&g)?;
                g.bytes.resize(n, 0);
                if let Some(f) = &mut g.file {
                    f.dirty = true;
                }
                Ok(Some(Value::AutomationNull))
            }
            ("flush", 0) => {
                let mut g = s.0.lock();
                if g.closed {
                    return Ok(Some(Value::AutomationNull));
                }
                g.flush_with(Some(cx))?;
                Ok(Some(Value::AutomationNull))
            }
            ("close" | "dispose", 0) => {
                let mut g = s.0.lock();
                if !g.closed {
                    g.flush_with(Some(cx))?;
                    g.closed = true;
                }
                Ok(Some(Value::AutomationNull))
            }
            ("copyto", 1 | 2) => {
                let target = arg(args, 0);
                let Some(dest) = stream_of(&target) else {
                    return Err(arg_null("destination"));
                };
                let mut g = s.0.lock();
                check(&g)?;
                let rest = g.read_into(usize::MAX / 2);
                drop(g);
                dest.0.lock().write_bytes(&rest)?;
                Ok(Some(Value::AutomationNull))
            }
            ("toarray", 0) => {
                let g = s.0.lock();
                Ok(Some(byte_array(cx, &g.bytes)))
            }
            ("getbuffer", 0) => {
                let g = s.0.lock();
                Ok(Some(byte_array(cx, &g.bytes)))
            }
            ("writeto", 1) => {
                let target = arg(args, 0);
                let Some(dest) = stream_of(&target) else {
                    return Err(arg_null("stream"));
                };
                let bytes = s.0.lock().bytes.clone();
                dest.0.lock().write_bytes(&bytes)?;
                Ok(Some(Value::AutomationNull))
            }
            _ => Ok(None),
        }
    }

    /// Disposes the stream and writes its buffered data.
    fn obj_dispose(&self, obj: &BclObject) {
        if let Some(s) = obj.data::<StreamData>() {
            let mut g = s.0.lock();
            if !g.closed {
                g.flush_with(None).ok();
                g.closed = true;
            }
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.ty.name.clone()
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("CanRead", "bool CanRead {get;}"),
                ("CanSeek", "bool CanSeek {get;}"),
                ("CanWrite", "bool CanWrite {get;}"),
                ("Length", "long Length {get;}"),
                ("Position", "long Position {get;set;}"),
                ("Name", "string Name {get;}"),
                ("Capacity", "int Capacity {get;set;}"),
                ("Close", "void Close()"),
                ("CopyTo", "void CopyTo(System.IO.Stream destination)"),
                ("Dispose", "void Dispose()"),
                ("Flush", "void Flush()"),
                ("GetBuffer", "byte[] GetBuffer()"),
                ("Read", "int Read(byte[] buffer, int offset, int count)"),
                ("ReadByte", "int ReadByte()"),
                (
                    "Seek",
                    "long Seek(long offset, System.IO.SeekOrigin origin)",
                ),
                ("SetLength", "void SetLength(long value)"),
                ("ToArray", "byte[] ToArray()"),
                ("Write", "void Write(byte[] buffer, int offset, int count)"),
                ("WriteByte", "void WriteByte(byte value)"),
                ("WriteTo", "void WriteTo(System.IO.Stream stream)"),
            ],
            false,
        )
    }
}

/// State of a text reader.
pub(crate) struct ReaderData {
    units: Mutex<(Vec<u16>, usize)>,
    enc: EncData,
    stream: Option<Value>,
    closed: Mutex<bool>,
}

/// A text reader of `type_name` over `text`.
pub(crate) fn reader_value(
    type_name: &str,
    text: &str,
    enc: EncData,
    stream: Option<Value>,
) -> ValueResult {
    make(
        type_name,
        ReaderData {
            units: Mutex::new((u16s(text), 0)),
            enc,
            stream,
            closed: Mutex::new(false),
        },
    )
}

/// Removes the byte order mark and returns the encoding and the length of the mark.
fn strip_bom(bytes: &[u8], enc: EncData, detect: bool) -> (EncData, usize) {
    if !detect {
        return (enc, 0);
    }
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        let mut e = EncData::UTF8;
        e.bom = true;
        return (e, 3);
    }
    if bytes.starts_with(&[0xFF, 0xFE, 0x00, 0x00])
        && let Some(e) = crate::text::by_name("utf-32")
    {
        return (e, 4);
    }
    if bytes.starts_with(&[0xFF, 0xFE])
        && let Some(e) = crate::text::by_name("utf-16")
    {
        return (e, 2);
    }
    if bytes.starts_with(&[0xFE, 0xFF])
        && let Some(e) = crate::text::by_name("utf-16be")
    {
        return (e, 2);
    }
    if bytes.starts_with(&[0x00, 0x00, 0xFE, 0xFF])
        && let Some(e) = crate::text::by_name("utf-32be")
    {
        return (e, 4);
    }
    (enc, 0)
}

/// Decodes the bytes of a text file: a byte order mark overrides `enc`.
pub(crate) fn decode_file(bytes: &[u8], enc: EncData) -> String {
    let (found, skip) = strip_bom(bytes, enc, true);
    found.decode(bytes.get(skip..).unwrap_or_default())
}

/// Opens a `StreamReader` over a file or a stream.
pub(crate) fn stream_reader(cx: &mut dyn CallContext, args: &[Value]) -> ValueResult {
    let Some(source) = args.first() else {
        return Err(no_overload("StreamReader", 0));
    };
    let mut enc = EncData::UTF8;
    let mut detect = true;
    for option in args.iter().skip(1) {
        match option {
            Value::Bool(b) => detect = *b,
            other => enc = encoding_arg(cx, other)?,
        }
    }
    let (bytes, stream) = match stream_of(source) {
        Some(s) => {
            let mut g = s.0.lock();
            if g.closed {
                return Err(closed_error());
            }
            let data = g.read_into(usize::MAX / 2);
            (data, Some(source.clone()))
        }
        None => {
            let text = text_arg(cx, source);
            let path = fs_path(cx, &text);
            let data = read_file_bytes(&path)?;
            (data, None)
        }
    };
    let (found, skip) = strip_bom(&bytes, enc, detect);
    reader_value(
        "System.IO.StreamReader",
        &found.decode(bytes.get(skip..).unwrap_or_default()),
        found,
        stream,
    )
}

/// Reads the next line from the units and advances the position.
fn next_line(units: &[u16], pos: &mut usize) -> Option<String> {
    if *pos >= units.len() {
        return None;
    }
    let start = *pos;
    let mut i = start;
    while units.get(i).is_some_and(|u| *u != 10 && *u != 13) {
        i += 1;
    }
    let line = from_u16(units.get(start..i).unwrap_or_default());
    if let Some(&terminator) = units.get(i) {
        if terminator == 13 && units.get(i + 1) == Some(&10) {
            i += 2;
        } else {
            i += 1;
        }
    }
    *pos = i;
    Some(line)
}

/// `StreamReader` and `StringReader`.
pub(crate) struct ReaderModule;

impl Module for ReaderModule {
    /// Constructs the reader of the type from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        if ty.entry.name == "System.IO.StringReader" {
            return match args {
                [text] => {
                    if text.is_null() {
                        return Err(arg_null("s"));
                    }
                    reader_value(
                        "System.IO.StringReader",
                        &text_arg(cx, text),
                        EncData::UTF8,
                        None,
                    )
                }
                _ => Err(crate::util::no_ctor("System.IO.StringReader")),
            };
        }
        stream_reader(cx, args)
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(r) = obj.data::<ReaderData>() else {
            return Ok(None);
        };
        Ok(Some(match name {
            "endofstream" => {
                let g = r.units.lock();
                Value::Bool(g.1 >= g.0.len())
            }
            "basestream" => match &r.stream {
                Some(s) => s.clone(),
                None => return Ok(None),
            },
            "currentencoding" => make("System.Text.Encoding", r.enc)?,
            _ => return Ok(None),
        }))
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(r) = obj.data::<ReaderData>() else {
            return Ok(None);
        };
        if *r.closed.lock() && !matches!(name, "close" | "dispose") {
            return Err(RuntimeError::new(
                "System.ObjectDisposedException",
                "Cannot read from a closed TextReader.",
            ));
        }
        match (name, args.len()) {
            ("readline", 0) => {
                let mut g = r.units.lock();
                let mut pos = g.1;
                let line = next_line(&g.0, &mut pos);
                g.1 = pos;
                Ok(Some(match line {
                    Some(l) => Value::string(l),
                    None => Value::Null,
                }))
            }
            ("readtoend", 0) => {
                let mut g = r.units.lock();
                let text = from_u16(g.0.get(g.1.min(g.0.len())..).unwrap_or_default());
                g.1 = g.0.len();
                Ok(Some(Value::string(text)))
            }
            ("read", 0) => {
                let mut g = r.units.lock();
                let Some(&unit) = g.0.get(g.1) else {
                    return Ok(Some(Value::Int32(-1)));
                };
                g.1 += 1;
                Ok(Some(Value::Int32(i32::from(unit))))
            }
            ("peek", 0) => {
                let g = r.units.lock();
                Ok(Some(Value::Int32(
                    g.0.get(g.1).map_or(-1, |u| i32::from(*u)),
                )))
            }
            ("read", 3) => {
                let (buffer, offset, count) = read_buffer_args(cx, args)?;
                let mut g = r.units.lock();
                let end = (g.1 + count).min(g.0.len());
                let chunk: Vec<u16> = g.0.get(g.1.min(end)..end).unwrap_or_default().to_vec();
                g.1 = end;
                if let Value::Array(array) = &buffer {
                    let mut slots = array.items.write();
                    for (slot, u) in slots
                        .get_mut(offset..)
                        .unwrap_or_default()
                        .iter_mut()
                        .zip(&chunk)
                    {
                        *slot = Value::Char(*u);
                    }
                }
                Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    chunk.len(),
                ))))
            }
            ("close" | "dispose", 0) => {
                *r.closed.lock() = true;
                Ok(Some(Value::AutomationNull))
            }
            _ => Ok(None),
        }
    }

    /// Disposes the reader.
    fn obj_dispose(&self, obj: &BclObject) {
        if let Some(r) = obj.data::<ReaderData>() {
            *r.closed.lock() = true;
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.ty.name.clone()
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("BaseStream", "System.IO.Stream BaseStream {get;}"),
                (
                    "CurrentEncoding",
                    "System.Text.Encoding CurrentEncoding {get;}",
                ),
                ("EndOfStream", "bool EndOfStream {get;}"),
                ("Close", "void Close()"),
                ("Dispose", "void Dispose()"),
                ("Peek", "int Peek()"),
                (
                    "Read",
                    "int Read(), int Read(char[] buffer, int index, int count)",
                ),
                ("ReadLine", "string ReadLine()"),
                ("ReadToEnd", "string ReadToEnd()"),
            ],
            false,
        )
    }
}

/// The input of the console as a reader.
pub(crate) struct ConsoleIn;

/// `Console.In`.
pub(crate) fn console_reader() -> ValueResult {
    make("System.IO.TextReader", ConsoleIn)
}

/// `System.IO.TextReader` of the console.
pub(crate) struct ConsoleReaderModule;

impl Module for ConsoleReaderModule {
    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        if obj.data::<ConsoleIn>().is_none() {
            return Ok(None);
        }
        match (name, args.len()) {
            ("readline", 0) => Ok(Some(match cx.host().read_line(None) {
                Some(l) => Value::string(l),
                None => Value::Null,
            })),
            ("readtoend", 0) => {
                let mut text = String::new();
                while let Some(line) = cx.host().read_line(None) {
                    text.push_str(&line);
                    text.push('\n');
                }
                Ok(Some(Value::string(text)))
            }
            ("read", 0) => Ok(Some(match cx.host().read_line(None) {
                Some(l) => Value::Int32(l.chars().next().map_or(10, |c| c as i32)),
                None => Value::Int32(-1),
            })),
            ("peek", 0) => Ok(Some(Value::Int32(-1))),
            ("close" | "dispose", 0) => Ok(Some(Value::AutomationNull)),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Close", "void Close()"),
                ("Peek", "int Peek()"),
                ("Read", "int Read()"),
                ("ReadLine", "string ReadLine()"),
                ("ReadToEnd", "string ReadToEnd()"),
            ],
            false,
        )
    }
}

/// Where a text writer sends its text.
enum Sink {
    Host(HostStream),
    Text(String),
    Stream { stream: Value, preamble: bool },
}

/// State of a text writer.
pub(crate) struct WriterData {
    sink: Mutex<Sink>,
    enc: EncData,
    newline: Mutex<Option<String>>,
    closed: Mutex<bool>,
}

/// Builds the writer value of the type for the sink and the encoding.
fn writer_value(type_name: &str, sink: Sink, enc: EncData) -> ValueResult {
    make(
        type_name,
        WriterData {
            sink: Mutex::new(sink),
            enc,
            newline: Mutex::new(None),
            closed: Mutex::new(false),
        },
    )
}

/// `Console.Out` and `Console.Error`.
pub(crate) fn host_writer(stream: HostStream) -> ValueResult {
    writer_value("System.IO.TextWriter", Sink::Host(stream), EncData::UTF8)
}

/// Writes the text to the sink of the writer.
fn emit(w: &WriterData, cx: &mut dyn CallContext, text: &str) -> Result<(), RuntimeError> {
    if *w.closed.lock() {
        return Err(RuntimeError::new(
            "System.ObjectDisposedException",
            "Cannot write to a closed TextWriter.",
        ));
    }
    let mut sink = w.sink.lock();
    match &mut *sink {
        Sink::Host(stream) => cx.host().write(*stream, text),
        Sink::Text(buffer) => buffer.push_str(text),
        Sink::Stream { stream, preamble } => {
            let Some(s) = stream_of(stream) else {
                return Ok(());
            };
            let mut g = s.0.lock();
            if g.closed {
                return Err(closed_error());
            }
            if *preamble {
                *preamble = false;
                if g.pos == 0 {
                    let mark = w.enc.preamble();
                    g.write_bytes(&mark)?;
                }
            }
            g.write_bytes(&w.enc.encode(text))?;
        }
    }
    Ok(())
}

/// Flushes the sink of the writer.
fn flush_sink(w: &WriterData, cx: &mut dyn CallContext) -> Result<(), RuntimeError> {
    let sink = w.sink.lock();
    if let Sink::Stream { stream, .. } = &*sink
        && let Some(s) = stream_of(stream)
    {
        let mut g = s.0.lock();
        if !g.closed {
            g.flush_with(Some(cx))?;
        }
    }
    Ok(())
}

/// Returns the line ending of the writer.
fn line_end(w: &WriterData, cx: &dyn CallContext) -> String {
    match &*w.newline.lock() {
        Some(custom) => custom.clone(),
        None => newline(cx).to_owned(),
    }
}

/// `StreamWriter`, `StringWriter` and the console writers.
pub(crate) struct WriterModule;

impl Module for WriterModule {
    /// Constructs the writer of the type from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        if ty.entry.name == "System.IO.StringWriter" {
            return writer_value(
                "System.IO.StringWriter",
                Sink::Text(String::new()),
                EncData::UTF8,
            );
        }
        let Some(target) = args.first() else {
            return Err(no_overload("StreamWriter", 0));
        };
        let mut enc = EncData {
            bom: false,
            ..EncData::UTF8
        };
        let mut append = false;
        for option in args.iter().skip(1) {
            match option {
                Value::Bool(b) => append = *b,
                other if plain_i128(other).is_some() => {}
                other => enc = encoding_arg(cx, other)?,
            }
        }
        let stream = if stream_of(target).is_some() {
            target.clone()
        } else {
            let text = text_arg(cx, target);
            open_file_stream(cx, &text, if append { 6 } else { 2 }, 2)?
        };
        let preamble = enc.bom && !append;
        writer_value(
            "System.IO.StreamWriter",
            Sink::Stream { stream, preamble },
            enc,
        )
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(w) = obj.data::<WriterData>() else {
            return Ok(None);
        };
        Ok(Some(match name {
            "newline" => Value::string(line_end(w, cx)),
            "encoding" => make("System.Text.Encoding", w.enc)?,
            "autoflush" => Value::Bool(false),
            "basestream" => match &*w.sink.lock() {
                Sink::Stream { stream, .. } => stream.clone(),
                _ => return Ok(None),
            },
            _ => return Ok(None),
        }))
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(w) = obj.data::<WriterData>() else {
            return Ok(false);
        };
        match name {
            "newline" => {
                *w.newline.lock() = Some(text_arg(cx, &value));
                Ok(true)
            }
            "autoflush" => Ok(true),
            _ => Ok(false),
        }
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(w) = obj.data::<WriterData>() else {
            return Ok(None);
        };
        match name {
            "write" | "writeline" => {
                if name == "write" && args.is_empty() {
                    return Err(no_overload("Write", 0));
                }
                let mut text = console_text(cx, args)?;
                if name == "writeline" {
                    text.push_str(&line_end(w, cx));
                }
                emit(w, cx, &text)?;
                Ok(Some(Value::AutomationNull))
            }
            "flush" => {
                flush_sink(w, cx)?;
                Ok(Some(Value::AutomationNull))
            }
            "close" | "dispose" => {
                if !*w.closed.lock() {
                    flush_sink(w, cx)?;
                    if let Sink::Stream { stream, .. } = &*w.sink.lock()
                        && let Some(s) = stream_of(stream)
                    {
                        s.0.lock().closed = true;
                    }
                    if matches!(&*w.sink.lock(), Sink::Stream { .. }) {
                        *w.closed.lock() = true;
                    }
                }
                Ok(Some(Value::AutomationNull))
            }
            "tostring" => Ok(Some(Value::string(self.obj_text(obj, cx)))),
            "getstringbuilder" => match &*w.sink.lock() {
                Sink::Text(text) => Ok(Some(crate::text::builder_with(text)?)),
                _ => Ok(None),
            },
            _ => Ok(None),
        }
    }

    /// Disposes the writer and flushes its sink.
    fn obj_dispose(&self, obj: &BclObject) {
        if let Some(w) = obj.data::<WriterData>()
            && let Sink::Stream { stream, .. } = &*w.sink.lock()
            && let Some(s) = stream_of(stream)
        {
            let mut g = s.0.lock();
            if !g.closed {
                g.flush_with(None).ok();
                g.closed = true;
            }
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        match obj.data::<WriterData>() {
            Some(w) => match &*w.sink.lock() {
                Sink::Text(text) => text.clone(),
                _ => obj.ty.name.clone(),
            },
            None => String::new(),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("AutoFlush", "bool AutoFlush {get;set;}"),
                ("BaseStream", "System.IO.Stream BaseStream {get;}"),
                ("Encoding", "System.Text.Encoding Encoding {get;}"),
                ("NewLine", "string NewLine {get;set;}"),
                ("Close", "void Close()"),
                ("Dispose", "void Dispose()"),
                ("Flush", "void Flush()"),
                (
                    "GetStringBuilder",
                    "System.Text.StringBuilder GetStringBuilder()",
                ),
                (
                    "Write",
                    "void Write(string value), void Write(char value), void Write(System.Object value), void Write(string format, System.Object arg0)",
                ),
                (
                    "WriteLine",
                    "void WriteLine(), void WriteLine(string value), void WriteLine(System.Object value), void WriteLine(string format, System.Object arg0)",
                ),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

/// State of a `BinaryReader` or `BinaryWriter`.
pub(crate) struct BinaryData {
    stream: Value,
    enc: EncData,
}

/// Returns the stream data and the encoding of the binary reader or writer from the arguments.
fn binary_stream(cx: &mut dyn CallContext, args: &[Value]) -> Result<BinaryData, RuntimeError> {
    let Some(first) = args.first() else {
        return Err(no_overload("BinaryReader", 0));
    };
    if stream_of(first).is_none() {
        return Err(RuntimeError::argument(
            "Stream was not readable. (Parameter 'input')",
        ));
    }
    let enc = match args.get(1) {
        Some(e @ Value::Instance(_)) | Some(e @ Value::String(_)) => encoding_arg(cx, e)?,
        _ => EncData {
            bom: false,
            ..EncData::UTF8
        },
    };
    Ok(BinaryData {
        stream: first.clone(),
        enc,
    })
}

/// Builds the error that reports that the end of the stream was reached.
fn eof() -> RuntimeError {
    RuntimeError::new(
        "System.IO.EndOfStreamException",
        "Unable to read beyond the end of the stream.",
    )
}

/// Reads exactly the given number of bytes from the stream.
fn take_exact(g: &mut StreamInner, n: usize) -> Result<Vec<u8>, RuntimeError> {
    if g.pos + n > g.bytes.len() {
        g.pos = g.bytes.len();
        return Err(eof());
    }
    Ok(g.read_into(n))
}

fn take_array<const N: usize>(g: &mut StreamInner) -> Result<[u8; N], RuntimeError> {
    <[u8; N]>::try_from(take_exact(g, N)?).map_err(|_| eof())
}

/// Reads a number encoded in seven-bit groups.
fn read_7bit(g: &mut StreamInner) -> Result<usize, RuntimeError> {
    let mut value = 0usize;
    let mut shift = 0;
    loop {
        let [byte] = take_array::<1>(g)?;
        value |= usize::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
        shift += 7;
        if shift > 35 {
            return Err(format_error(
                "Too many bytes in what should have been a 7-bit encoded Int32.",
            ));
        }
    }
}

/// `BinaryReader`.
pub(crate) struct BinaryReaderModule;

impl Module for BinaryReaderModule {
    /// Constructs the binary reader from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        make("System.IO.BinaryReader", binary_stream(cx, args)?)
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(b) = obj.data::<BinaryData>() else {
            return Ok(None);
        };
        Ok(match name {
            "basestream" => Some(b.stream.clone()),
            _ => None,
        })
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(b) = obj.data::<BinaryData>() else {
            return Ok(None);
        };
        let Some(s) = stream_of(&b.stream) else {
            return Ok(None);
        };
        let mut g = s.0.lock();
        if g.closed {
            return Err(closed_error());
        }
        let value = match (name, args.len()) {
            ("readbyte", 0) => Value::Byte(u8::from_le_bytes(take_array(&mut g)?)),
            ("readsbyte", 0) => Value::SByte(i8::from_le_bytes(take_array(&mut g)?)),
            ("readboolean", 0) => Value::Bool(u8::from_le_bytes(take_array(&mut g)?) != 0),
            ("readint16", 0) => Value::Int16(i16::from_le_bytes(take_array(&mut g)?)),
            ("readuint16", 0) => Value::UInt16(u16::from_le_bytes(take_array(&mut g)?)),
            ("readint32", 0) => Value::Int32(i32::from_le_bytes(take_array(&mut g)?)),
            ("readuint32", 0) => Value::UInt32(u32::from_le_bytes(take_array(&mut g)?)),
            ("readint64", 0) => Value::Int64(i64::from_le_bytes(take_array(&mut g)?)),
            ("readuint64", 0) => Value::UInt64(u64::from_le_bytes(take_array(&mut g)?)),
            ("readsingle", 0) => Value::Single(f32::from_le_bytes(take_array(&mut g)?)),
            ("readdouble", 0) => Value::Double(f64::from_le_bytes(take_array(&mut g)?)),
            ("readchar", 0) => Value::Char(u16::from_le_bytes(take_array(&mut g)?)),
            ("readbytes", 1) => {
                let n = to_usize(cx, &arg(args, 0), "count")?;
                let end = (g.pos + n).min(g.bytes.len());
                let data = g
                    .bytes
                    .get(g.pos.min(end)..end)
                    .unwrap_or_default()
                    .to_vec();
                g.pos = end;
                byte_array(cx, &data)
            }
            ("readstring", 0) => {
                let len = read_7bit(&mut g)?;
                let data = take_exact(&mut g, len)?;
                Value::string(b.enc.decode(&data))
            }
            ("peekchar", 0) => {
                let save = g.pos;
                let r = g
                    .bytes
                    .get(g.pos..)
                    .and_then(|rest| rest.first_chunk::<2>())
                    .map_or(-1, |pair| i32::from(u16::from_le_bytes(*pair)));
                g.pos = save;
                Value::Int32(r)
            }
            ("close" | "dispose", 0) => Value::AutomationNull,
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("BaseStream", "System.IO.Stream BaseStream {get;}"),
                ("Close", "void Close()"),
                ("PeekChar", "int PeekChar()"),
                ("ReadBoolean", "bool ReadBoolean()"),
                ("ReadByte", "byte ReadByte()"),
                ("ReadBytes", "byte[] ReadBytes(int count)"),
                ("ReadChar", "char ReadChar()"),
                ("ReadDouble", "double ReadDouble()"),
                ("ReadInt16", "short ReadInt16()"),
                ("ReadInt32", "int ReadInt32()"),
                ("ReadInt64", "long ReadInt64()"),
                ("ReadSByte", "sbyte ReadSByte()"),
                ("ReadSingle", "float ReadSingle()"),
                ("ReadString", "string ReadString()"),
                ("ReadUInt16", "ushort ReadUInt16()"),
                ("ReadUInt32", "uint ReadUInt32()"),
                ("ReadUInt64", "ulong ReadUInt64()"),
            ],
            false,
        )
    }
}

/// `BinaryWriter`.
pub(crate) struct BinaryWriterModule;

impl Module for BinaryWriterModule {
    /// Constructs the binary writer from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        make("System.IO.BinaryWriter", binary_stream(cx, args)?)
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(b) = obj.data::<BinaryData>() else {
            return Ok(None);
        };
        Ok(match name {
            "basestream" => Some(b.stream.clone()),
            _ => None,
        })
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(b) = obj.data::<BinaryData>() else {
            return Ok(None);
        };
        let Some(s) = stream_of(&b.stream) else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("write", 1) => {
                let bytes: Vec<u8> = match &arg(args, 0) {
                    Value::Byte(n) => vec![*n],
                    Value::SByte(n) => n.to_le_bytes().to_vec(),
                    Value::Bool(v) => vec![u8::from(*v)],
                    Value::Char(c) => c.to_le_bytes().to_vec(),
                    Value::Int16(n) => n.to_le_bytes().to_vec(),
                    Value::UInt16(n) => n.to_le_bytes().to_vec(),
                    Value::Int32(n) => n.to_le_bytes().to_vec(),
                    Value::UInt32(n) => n.to_le_bytes().to_vec(),
                    Value::Int64(n) => n.to_le_bytes().to_vec(),
                    Value::UInt64(n) => n.to_le_bytes().to_vec(),
                    Value::Single(n) => n.to_le_bytes().to_vec(),
                    Value::Double(n) => n.to_le_bytes().to_vec(),
                    Value::Array(_) => to_bytes(cx, &arg(args, 0))?,
                    Value::String(text) => {
                        let data = b.enc.encode(text);
                        let mut out = Vec::new();
                        let mut len = data.len();
                        loop {
                            let low = num_traits::AsPrimitive::<u8>::as_(len & 0x7f);
                            len >>= 7;
                            if len == 0 {
                                out.push(low);
                                break;
                            }
                            out.push(low | 0x80);
                        }
                        out.extend(data);
                        out
                    }
                    other => {
                        let n = to_f64(cx, other)?;
                        n.to_le_bytes().to_vec()
                    }
                };
                let mut g = s.0.lock();
                if g.closed {
                    return Err(closed_error());
                }
                g.write_bytes(&bytes)?;
                Ok(Some(Value::AutomationNull))
            }
            ("write", 3) => {
                let (buffer, offset, count) = read_buffer_args(cx, args)?;
                let bytes = to_bytes(cx, &buffer)?;
                s.0.lock()
                    .write_bytes(bytes.get(offset..offset + count).unwrap_or_default())?;
                Ok(Some(Value::AutomationNull))
            }
            ("flush", 0) => {
                s.0.lock().flush_with(Some(cx))?;
                Ok(Some(Value::AutomationNull))
            }
            ("seek", 2) => {
                let offset = to_i64(cx, &arg(args, 0))?;
                let origin =
                    enum_arg(&arg(args, 1), SEEK_ORIGIN).ok_or_else(|| arg_range("origin"))?;
                let mut g = s.0.lock();
                let base = match origin {
                    0 => 0i64,
                    1 => num_traits::AsPrimitive::<i64>::as_(g.pos),
                    _ => num_traits::AsPrimitive::<i64>::as_(g.bytes.len()),
                };
                g.pos = usize::try_from(base + offset).map_err(|_| arg_range("offset"))?;
                Ok(Some(Value::Int64(num_traits::AsPrimitive::<i64>::as_(
                    g.pos,
                ))))
            }
            ("close" | "dispose", 0) => {
                let mut g = s.0.lock();
                if !g.closed {
                    g.flush_with(Some(cx))?;
                    g.closed = true;
                }
                Ok(Some(Value::AutomationNull))
            }
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("BaseStream", "System.IO.Stream BaseStream {get;}"),
                ("Close", "void Close()"),
                ("Flush", "void Flush()"),
                ("Seek", "long Seek(int offset, System.IO.SeekOrigin origin)"),
                (
                    "Write",
                    "void Write(byte value), void Write(int value), void Write(long value), void Write(double value), void Write(string value), void Write(byte[] buffer), void Write(char value), void Write(bool value)",
                ),
            ],
            false,
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
