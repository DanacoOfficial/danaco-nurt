// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bindings/dotnet/src/Danaco.Nurt/Rpc/ProcessBackend.cs
// Responsibility:   Source file bindings/dotnet/src/Danaco.Nurt/Rpc/ProcessBackend.cs.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.14, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

using System;
using System.IO;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;

namespace Danaco.Nurt;

/// <summary>
/// Backend that reaches Danaco Nurt through a supervised child process
/// <c>nurt serve --stdio</c>. The process is started on the first call and started again
/// by the next call after it exits.
/// </summary>
internal sealed class ProcessBackend : IBackend
{
    private readonly string _executable;
    private readonly NurtClientOptions _options;
    private readonly SemaphoreSlim _connectLock = new(1, 1);
    private RpcConnection? _connection;
    private int _disposed;

    public ProcessBackend(string executable, NurtClientOptions options)
    {
        _executable = executable;
        _options = options;
    }

    public BackendKind Kind => BackendKind.Process;

    /// <summary>Identifier of the running child process; <see langword="null"/> before the first call.</summary>
    internal int? ProcessId => Volatile.Read(ref _connection) is { IsAlive: true } connection ? connection.ProcessId : null;

    public async Task<NurtResponse> RunAsync(byte[] envelope, CancellationToken cancellationToken) =>
        NurtResponse.FromElement(await CallAsync("run", envelope, cancellationToken).ConfigureAwait(false));

    public async Task<IExecutionHandle> StartAsync(byte[] envelope, EventQueue events, CancellationToken cancellationToken)
    {
        RpcConnection connection = await ConnectAsync(cancellationToken).ConfigureAwait(false);
        PendingCall call = await connection.BeginAsync("run", envelope, events, useSlot: true, cancellationToken).ConfigureAwait(false);
        return new ProcessExecution(connection, call, events);
    }

    public async Task<CheckResult> CheckAsync(byte[] envelope, CancellationToken cancellationToken)
    {
        JsonElement result = await CallAsync("check", envelope, cancellationToken).ConfigureAwait(false);
        return new CheckResult(result, JsonRead.Property(result, "diagnostics"));
    }

    public async Task<ParseResult> ParseAsync(string program, NotationVariant variant, CancellationToken cancellationToken)
    {
        var parameters = new SyntaxParams { Program = program, Variant = WireFormat.VariantName(variant) };
        JsonElement result = await CallAsync("parse", Serialize(parameters), cancellationToken).ConfigureAwait(false);
        return new ParseResult(JsonRead.Property(result, "ast"), JsonRead.Property(result, "diagnostics"), LanguageError.ErrorElement(result));
    }

    public async Task<string> PrintAsync(JsonElement ast, NotationVariant variant, CancellationToken cancellationToken)
    {
        var parameters = new SyntaxParams { Ast = ast, Variant = WireFormat.VariantName(variant) };
        return Text(await QueryAsync("print", Serialize(parameters), cancellationToken).ConfigureAwait(false), "print");
    }

    public async Task<CorrectResult> CorrectAsync(string program, NotationVariant variant, CancellationToken cancellationToken)
    {
        var parameters = new SyntaxParams { Program = program, Variant = WireFormat.VariantName(variant) };
        return new CorrectResult(await CallAsync("correct", Serialize(parameters), cancellationToken).ConfigureAwait(false), program);
    }

    public async Task<NurtResponse> PageAsync(string cursor, int? limit, CancellationToken cancellationToken)
    {
        byte[] parameters = JsonSerializer.SerializeToUtf8Bytes(new PageParams { Cursor = cursor, Limit = limit }, WireJsonContext.Default.PageParams);
        return NurtResponse.FromElement(await CallAsync("page", parameters, cancellationToken).ConfigureAwait(false));
    }

    public async Task<string> DescribeAsync(DescribeParams selector, CancellationToken cancellationToken)
    {
        var subject = new DescribeSubjectParams
        {
            Subject = selector.Name ?? selector.Layer,
            Language = selector.Language,
        };
        byte[] parameters = JsonSerializer.SerializeToUtf8Bytes(subject, WireJsonContext.Default.DescribeSubjectParams);
        return Text(await QueryAsync("describe", parameters, cancellationToken).ConfigureAwait(false), "describe");
    }

    public async Task<string> HelpAsync(string? topic, CancellationToken cancellationToken)
    {
        byte[] parameters = JsonSerializer.SerializeToUtf8Bytes(new HelpParams { Topic = topic }, WireJsonContext.Default.HelpParams);
        return Text(await QueryAsync("help", parameters, cancellationToken).ConfigureAwait(false), "help");
    }

    public Task<JsonElement> CatalogAsync(JsonElement? what, CancellationToken cancellationToken) =>
        CallAsync("catalog", CatalogMembers(what), cancellationToken);

    public Task<JsonElement> SchemaAsync(string which, CancellationToken cancellationToken) =>
        QueryAsync("schema", JsonSerializer.SerializeToUtf8Bytes(new SchemaParams { Which = which }, WireJsonContext.Default.SchemaParams), cancellationToken);

    public Task<JsonElement> HistoryAsync(JsonElement? query, CancellationToken cancellationToken) =>
        CallAsync("history", HistoryMembers(query), cancellationToken);

    public Task<JsonElement> SpaceAsync(string? volume, CancellationToken cancellationToken) =>
        CallAsync("space", JsonSerializer.SerializeToUtf8Bytes(new SpaceParams { Volume = volume }, WireJsonContext.Default.SpaceParams), cancellationToken);

    public Task<JsonElement> InfoAsync(CancellationToken cancellationToken) =>
        CallAsync("info", null, cancellationToken);

    public void Dispose()
    {
        if (Interlocked.Exchange(ref _disposed, 1) != 0)
        {
            return;
        }

        Interlocked.Exchange(ref _connection, null)?.Close(_options.ShutdownTimeout);
        _connectLock.Dispose();
    }

    public ValueTask DisposeAsync() => new(Task.Run(Dispose));

    private static byte[] Serialize(SyntaxParams parameters) =>
        JsonSerializer.SerializeToUtf8Bytes(parameters, WireJsonContext.Default.SyntaxParams);

    /// <summary>Uses the selector object as the parameters; no parameters when it is absent.</summary>
    private static byte[]? Members(JsonElement? value) =>
        value is { } present ? WireFormat.Compact(present) : null;

    /// <summary>The parameters of <c>catalog</c>: the selection of a group or a command is the member <c>what</c>.</summary>
    private static byte[]? CatalogMembers(JsonElement? what)
    {
        if (what is not { } selection || selection.ValueKind == JsonValueKind.Null)
        {
            return null;
        }

        using var stream = new MemoryStream();
        using (var writer = new Utf8JsonWriter(stream))
        {
            writer.WriteStartObject();
            writer.WritePropertyName("what");
            selection.WriteTo(writer);
            writer.WriteEndObject();
        }

        return stream.ToArray();
    }

    /// <summary>The parameters of <c>history</c>: an object is the query itself, the text of a query is the member <c>query</c>.</summary>
    private static byte[]? HistoryMembers(JsonElement? query)
    {
        if (query is not { ValueKind: JsonValueKind.String } text)
        {
            return Members(query);
        }

        using var stream = new MemoryStream();
        using (var writer = new Utf8JsonWriter(stream))
        {
            writer.WriteStartObject();
            writer.WriteString("query", text.GetString());
            writer.WriteEndObject();
        }

        return stream.ToArray();
    }

    /// <summary>
    /// Reads a text result: a JSON string, an object with the member <c>text</c>, or an object whose member
    /// <c>description</c> is a string or an object with the member <c>text</c>.
    /// </summary>
    private static string Text(JsonElement result, string method)
    {
        if (result.ValueKind == JsonValueKind.String)
        {
            return result.GetString()!;
        }

        if (JsonRead.String(result, "text") is { } text)
        {
            return text;
        }

        if (JsonRead.Property(result, "description") is { } description)
        {
            if (description.ValueKind == JsonValueKind.String)
            {
                return description.GetString()!;
            }

            if (JsonRead.String(description, "text") is { } described)
            {
                return described;
            }
        }

        throw new NurtCallException(CallStatus.Internal, method + ": result carries no text");
    }

    /// <summary>
    /// Calls a method that has no response of its own to carry a language error. The server answers such an error
    /// with a failed response, which is raised: an unknown value of an argument as <see cref="CallStatus.InvalidArgument"/>,
    /// any other error as <see cref="NurtLanguageException"/>.
    /// </summary>
    private async Task<JsonElement> QueryAsync(string method, byte[]? parameters, CancellationToken cancellationToken)
    {
        JsonElement result = await CallAsync(method, parameters, cancellationToken).ConfigureAwait(false);
        if (JsonRead.Property(result, "report") is not { } report || JsonRead.String(report, "status") != "failed")
        {
            return result;
        }

        NurtResponse response = NurtResponse.FromElement(result);
        if (response.Error is not { } error)
        {
            return result;
        }

        throw error.Code == "E_UNKNOWN_VALUE"
            ? new NurtCallException(CallStatus.InvalidArgument, error.Code + ": " + error.Message)
            : new NurtLanguageException(response);
    }

    private async Task<JsonElement> CallAsync(string method, byte[]? parameters, CancellationToken cancellationToken)
    {
        RpcConnection connection = await ConnectAsync(cancellationToken).ConfigureAwait(false);
        return await connection.CallAsync(method, parameters, useSlot: true, cancellationToken).ConfigureAwait(false);
    }

    private async Task<RpcConnection> ConnectAsync(CancellationToken cancellationToken)
    {
        if (Volatile.Read(ref _connection) is { IsAlive: true } current)
        {
            return current;
        }

        Guard.NotDisposed(Volatile.Read(ref _disposed) != 0, this);
        await _connectLock.WaitAsync(cancellationToken).ConfigureAwait(false);
        try
        {
            Guard.NotDisposed(Volatile.Read(ref _disposed) != 0, this);
            if (_connection is { IsAlive: true } existing)
            {
                return existing;
            }

            Interlocked.Exchange(ref _connection, null)?.Close(TimeSpan.Zero);
            RpcConnection started = await RpcConnection.OpenAsync(_executable, _options, cancellationToken).ConfigureAwait(false);
            Volatile.Write(ref _connection, started);
            if (Volatile.Read(ref _disposed) != 0)
            {
                Interlocked.Exchange(ref _connection, null)?.Close(TimeSpan.Zero);
                throw new ObjectDisposedException(typeof(ProcessBackend).FullName);
            }

            return started;
        }
        finally
        {
            try
            {
                _connectLock.Release();
            }
            catch (ObjectDisposedException)
            {
                // The backend was disposed while this call held the lock; nothing waits for it any more.
            }
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
