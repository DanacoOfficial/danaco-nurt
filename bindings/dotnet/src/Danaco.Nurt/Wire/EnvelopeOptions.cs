// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bindings/dotnet/src/Danaco.Nurt/Wire/EnvelopeOptions.cs
// Responsibility:   Source file bindings/dotnet/src/Danaco.Nurt/Wire/EnvelopeOptions.cs.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

using System.Collections.Generic;
using System.Text.Json.Serialization;

namespace Danaco.Nurt;

internal sealed class EnvelopeOptions
{
    [JsonPropertyName("preview")]
    public bool? Preview { get; set; }

    [JsonPropertyName("approve")]
    public bool? Approve { get; set; }

    [JsonPropertyName("base")]
    public string? Base { get; set; }

    [JsonPropertyName("limit")]
    public int? Limit { get; set; }

    [JsonPropertyName("fields")]
    public IReadOnlyList<string>? Fields { get; set; }

    [JsonPropertyName("format")]
    public string? Format { get; set; }

    [JsonPropertyName("verbosity")]
    public string? Verbosity { get; set; }

    [JsonPropertyName("diff")]
    public string? Diff { get; set; }

    [JsonPropertyName("diff_context")]
    public int? DiffContext { get; set; }

    [JsonPropertyName("max_chars")]
    public int? MaxChars { get; set; }

    [JsonPropertyName("budget_chars")]
    public int? BudgetChars { get; set; }

    [JsonPropertyName("save_to")]
    public string? SaveTo { get; set; }

    [JsonPropertyName("timeout")]
    public string? Timeout { get; set; }

    [JsonPropertyName("session")]
    public string? Session { get; set; }

    [JsonPropertyName("language")]
    public string? Language { get; set; }

    [JsonPropertyName("script")]
    public bool? Script { get; set; }

    [JsonPropertyName("trace")]
    public bool? Trace { get; set; }

    [JsonPropertyName("privilege")]
    public string? Privilege { get; set; }

    [JsonPropertyName("as_user")]
    public string? AsUser { get; set; }

    [JsonPropertyName("answer")]
    public bool? Answer { get; set; }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
