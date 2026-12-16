// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bindings/dotnet/src/Danaco.Nurt/Interop/EngineHandle.cs
// Responsibility:   Source file bindings/dotnet/src/Danaco.Nurt/Interop/EngineHandle.cs.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

using System;
using System.Runtime.InteropServices;

namespace Danaco.Nurt;

/// <summary>Owned handle of <c>nurt_engine</c>, closed with <c>nurt_engine_close</c>.</summary>
internal sealed class EngineHandle : SafeHandle
{
    public EngineHandle()
        : base(IntPtr.Zero, ownsHandle: true)
    {
    }

    public override bool IsInvalid => handle == IntPtr.Zero;

    protected override bool ReleaseHandle()
    {
        NativeMethods.EngineClose(handle);
        return true;
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
