// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bindings/dotnet/src/Danaco.Nurt/NurtResponse.cs
// Responsibility:   Source file bindings/dotnet/src/Danaco.Nurt/NurtResponse.cs.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

using System.Collections.Generic;
using System.Text.Json;

namespace Danaco.Nurt;

/// <summary>
/// Response <c>nurt-response/1</c> to a request: the effect report and, for text formats,
/// the rendered text.
/// </summary>
/// <remarks>
/// An error of the language is not an exception: <see cref="Ok"/> is <see langword="false"/>
/// and <see cref="Error"/> describes it.
/// </remarks>
public sealed class NurtResponse
{
    private NurtResponse(string raw, JsonElement element)
    {
        Raw = raw;
        Element = element;
        Report = Report.Read(element);
        List<Report> reports = [];
        if (JsonRead.Property(element, "reports") is { ValueKind: JsonValueKind.Array } items)
        {
            foreach (JsonElement item in items.EnumerateArray())
            {
                if (item.ValueKind == JsonValueKind.Object)
                {
                    reports.Add(new Report(item));
                }
            }
        }

        Reports = reports;
        JsonElement? rendered = JsonRead.Property(element, "rendered");
        Text = rendered is { ValueKind: JsonValueKind.Object } value ? JsonRead.String(value, "text") : null;
    }

    /// <summary>Effect report of the program.</summary>
    public Report Report { get; }

    /// <summary>
    /// Reports of the pipelines of a script that ran several operations, in program order; empty for a
    /// program with a single operation. They are not paged and carry no cursor.
    /// </summary>
    public IReadOnlyList<Report> Reports { get; }

    /// <summary>Text rendered from the report; <see langword="null"/> for the format <see cref="OutputFormat.Json"/>.</summary>
    public string? Text { get; }

    /// <summary><see langword="true"/> when the report carries no error of the language.</summary>
    public bool Ok => Report.Error is null;

    /// <summary>Error of the language; <see langword="null"/> when <see cref="Ok"/> is <see langword="true"/>.</summary>
    public LanguageError? Error => Report.Error;

    /// <summary>Cursor of the next page; <see langword="null"/> on the last page.</summary>
    public string? NextCursor => Report.NextCursor;

    /// <summary>The response as received, in JSON.</summary>
    public string Raw { get; }

    /// <summary>The response as a JSON element.</summary>
    public JsonElement Element { get; }

    internal static NurtResponse Parse(string json) => new(json, JsonRead.Parse(json, "response"));

    internal static NurtResponse FromElement(JsonElement element) => new(element.GetRawText(), element.Clone());

    internal NurtResponse ThrowIfRequested(RunOptions? options)
    {
        if (options is { ThrowOnLanguageError: true } && !Ok)
        {
            throw new NurtLanguageException(this);
        }

        return this;
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
