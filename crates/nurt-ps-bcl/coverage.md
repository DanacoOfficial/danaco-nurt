<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           crates/nurt-ps-bcl/coverage.md -->
<!-- Responsibility:   Documents coverage.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Coverage of the emulated base class library

This file lists, for every type that `nurt-ps-bcl` resolves, the members that
are implemented and the members of the .NET 9 type that are not. A type that
is not listed here is reported by the runtime with `E_DOTNET_UNAVAILABLE`.
Members that are not named in either column are absent.

General limits:

- Strings are stored as UTF-8; every index, length and count is in UTF-16
  code units.
- Culture data exists for `en-US`, `en-GB`, `pl-PL`, `de-DE`, `fr-FR` and the
  invariant culture. Culture-sensitive string comparison approximates the
  collation of the invariant culture (base letters first, lower case before
  upper case).
- `Random` does not reproduce the sequence of .NET for a given seed; a seeded
  instance is repeatable within Danaco Nurt.
- Delegate arguments (`Func`, `Action`, `Predicate`, `Comparison`) are script
  blocks and receive their arguments as `$args` and `$_`.
- Writes to the file system go through the system gateway of the session
  (`write`, `copy`, `move`, `remove`, `create`); without a gateway they use
  `std::fs`. Content that is not valid UTF-8 is written with `std::fs`.
- A `FileStream` holds the whole file in memory and writes it on `Flush`,
  `Close` or `Dispose`.

## Primitive types

| Type | Implemented | Not implemented |
|---|---|---|
| `System.Object` | `new()`, `Equals`, `ReferenceEquals`, `GetHashCode`, `GetType`, `ToString` | `MemberwiseClone`, `Finalize` |
| `System.String` | `Length`, `Chars`, `Substring`, `IndexOf`, `LastIndexOf`, `IndexOfAny`, `LastIndexOfAny`, `Contains`, `StartsWith`, `EndsWith`, `Replace`, `Split`, `Trim`, `TrimStart`, `TrimEnd`, `PadLeft`, `PadRight`, `ToUpper`, `ToLower`, `ToUpperInvariant`, `ToLowerInvariant`, `Insert`, `Remove`, `ToCharArray`, `Normalize`, `IsNormalized`, `CompareTo`, `Equals`, `ToString`, `Clone`, `Empty`, `IsNullOrEmpty`, `IsNullOrWhiteSpace`, `Join`, `Format`, `Concat`, `Compare`, `CompareOrdinal`, `Equals`, `Copy`, `Intern`, constructors | `GetEnumerator`, `EnumerateRunes`, `CopyTo`, `Create`, `Split` with `string[]` and count, culture-specific comparison rules other than the approximation, `TrimStart(string)` |
| `System.Char` | `IsDigit`, `IsLetter`, `IsLetterOrDigit`, `IsUpper`, `IsLower`, `IsWhiteSpace`, `IsPunctuation`, `IsControl`, `IsSymbol`, `IsSeparator`, `IsNumber`, `IsSurrogate`, `IsHighSurrogate`, `IsLowSurrogate`, `ToUpper`, `ToLower`, `ToUpperInvariant`, `ToLowerInvariant`, `Parse`, `TryParse`, `GetNumericValue`, `ConvertFromUtf32`, `ConvertToUtf32`, `MaxValue`, `MinValue`, `ToString`, `CompareTo`, `Equals` | `GetUnicodeCategory`, `IsBetween`, `IsAscii*` variants, `GetNumericValue` for non-decimal digits |
| `System.Boolean` | `Parse`, `TryParse`, `TrueString`, `FalseString`, `ToString`, `CompareTo`, `Equals` | `TryFormat` |
| `System.Byte`, `SByte`, `Int16`, `UInt16`, `Int32`, `UInt32`, `Int64`, `UInt64` | `Parse` (text, provider, `NumberStyles`), `TryParse`, `MaxValue`, `MinValue`, `Max`, `Min`, `Abs`, `Sign`, `Clamp`, `ToString` with all standard and custom formats and a culture, `CompareTo`, `Equals`, `GetHashCode` | generic math statics (`CreateChecked`, `Log2`, `IsPow2`), `TryFormat`, `Parse` of `ReadOnlySpan<char>`, `NumberFormatInfo` as provider |
| `System.Single`, `System.Double` | the integer members, `Epsilon`, `NaN`, `PositiveInfinity`, `NegativeInfinity`, `IsNaN`, `IsInfinity`, `IsPositiveInfinity`, `IsNegativeInfinity`, `IsFinite` | `BitIncrement`, `BitDecrement`, `IsNormal`, `IsSubnormal`, `Round` |
| `System.Decimal` | `Parse`, `TryParse`, `MaxValue`, `MinValue`, `Zero`, `One`, `MinusOne`, `ToString`, `CompareTo`, `Equals` | `Add`, `Subtract`, `Multiply`, `Divide`, `Remainder`, `Round`, `Floor`, `Ceiling`, `Truncate`, `GetBits`, `Negate` (use `[Math]` for rounding) |
| `System.Numerics.BigInteger` | `Parse`, `TryParse`, `Zero`, `One`, `MinusOne`, `Pow`, `Abs`, `Add`, `Subtract`, `Multiply`, `Divide`, `Remainder`, `ModPow`, `GreatestCommonDivisor`, `Negate`, `Compare`, `IsZero`, `IsOne`, `IsEven`, `Sign`, `ToString`, `ToString("X")` | `Log`, `DivRem`, `ToByteArray`, `IsPowerOfTwo`, bit shifts, `NumberStyles` overloads |
| `System.Void`, `System.ValueType`, `System.Enum` (base) | `System.Enum`: `GetNames`, `GetValues`, `GetName`, `IsDefined`, `Parse`, `TryParse`, `ToObject`, `GetUnderlyingType` | `Enum.Format`, `HasFlag` on the base type (available on each enum type) |
| `System.Array` | `Length`, `LongLength`, `Rank`, `IsFixedSize`, `IsReadOnly`, `IsSynchronized`, `SyncRoot`, `GetValue`, `SetValue`, `GetLength`, `GetLowerBound`, `GetUpperBound`, `Clone`, `CopyTo`, `GetEnumerator`, `Contains`, `IndexOf`, `Reverse`, `Sort` (with comparison script block), `LastIndexOf`, `Copy`, `Resize`, `Clear`, `Fill`, `Exists`, `TrueForAll`, `Find`, `FindAll`, `FindIndex`, `FindLast`, `FindLastIndex`, `ForEach`, `ConvertAll`, `BinarySearch`, `CreateInstance` (one dimension), `Empty` | multi-dimensional arrays, `AsReadOnly`, `Sort` with keys and comparer objects, `ConstrainedCopy`, `Initialize` for value types |

## System

| Type | Implemented | Not implemented |
|---|---|---|
| `System.Math` | `PI`, `E`, `Tau`, `Abs`, `Acos`, `Acosh`, `Asin`, `Asinh`, `Atan`, `Atan2`, `Atanh`, `BigMul` (int, int), `Cbrt`, `Ceiling`, `Clamp`, `CopySign`, `Cos`, `Cosh`, `DivRem` (with `[ref]`), `Exp`, `Floor`, `FusedMultiplyAdd`, `IEEERemainder`, `Log`, `Log10`, `Log2`, `Max`, `MaxMagnitude`, `Min`, `MinMagnitude`, `Pow`, `Round` (digits, `MidpointRounding`; banker's rounding by default), `ScaleB`, `Sign`, `Sin`, `Sinh`, `Sqrt`, `Tan`, `Tanh`, `Truncate` | `ILogB`, `BitIncrement`, `BitDecrement`, `ReciprocalEstimate`, `SinCos`, `DivRem` returning a tuple, `Round` rounds integers as `double` |
| `System.Convert` | `ToInt16`, `ToInt32`, `ToInt64`, `ToUInt16`, `ToUInt32`, `ToUInt64`, `ToByte`, `ToSByte`, `ToDouble`, `ToSingle`, `ToDecimal` (with base 2, 8, 10, 16 for text), `ToBoolean`, `ToChar`, `ToString` (value, base, provider), `ToBase64String`, `FromBase64String`, `ToHexString`, `ToHexStringLower`, `FromHexString`, `ChangeType` with a type, `ToDateTime`, `IsDBNull` | `ChangeType` with `TypeCode`, `ToBase64CharArray`, `FromBase64CharArray`, `GetTypeCode`, `ToDateTime` with `IFormatProvider` for non-culture providers |
| `System.BitConverter` | `IsLittleEndian`, `GetBytes` (bool, char, integers, floats), `ToInt16`, `ToUInt16`, `ToInt32`, `ToUInt32`, `ToInt64`, `ToUInt64`, `ToSingle`, `ToDouble`, `ToBoolean`, `ToChar`, `ToString`, `DoubleToInt64Bits`, `Int64BitsToDouble`, `SingleToInt32Bits`, `Int32BitsToSingle` | `ToHalf`, `GetBytes(Half)`, `TryWriteBytes` |
| `System.Random` | `new()`, `new(seed)`, `Shared`, `Next` (three overloads), `NextInt64` (three overloads), `NextDouble`, `NextSingle`, `NextBytes` | `GetItems`, `Shuffle`, the .NET sequence for a seed |
| `System.GC` | `MaxGeneration`, `Collect`, `CollectionCount`, `GetTotalMemory`, `GetTotalAllocatedBytes`, `KeepAlive`, `SuppressFinalize`, `WaitForPendingFinalizers`, `AddMemoryPressure`, `RemoveMemoryPressure`, `GetGeneration` (stand-ins without effect) | everything else |
| `System.Environment` | `NewLine`, `MachineName`, `UserName`, `UserDomainName`, `UserInteractive`, `OSVersion`, `ProcessorCount`, `Is64BitOperatingSystem`, `Is64BitProcess`, `CurrentDirectory` (read), `TickCount`, `TickCount64`, `ProcessId`, `CurrentManagedThreadId`, `Version`, `SystemDirectory`, `SystemPageSize`, `ProcessPath`, `ExitCode`, `GetEnvironmentVariable`, `GetEnvironmentVariables`, `SetEnvironmentVariable` (process target), `ExpandEnvironmentVariables`, `GetFolderPath`, `GetCommandLineArgs`, `GetLogicalDrives`, `Exit`, `FailFast` | `CurrentDirectory` setter (the runtime interface has no setter), user and machine targets of the environment functions, `StackTrace`, `CommandLine` |
| `System.OperatingSystem` (value of `OSVersion`) | `Platform`, `Version`, `VersionString`, `ServicePack`, `ToString` | the static `OperatingSystem.Is*` methods |
| `System.Console` | `Out`, `Error`, `In`, `WriteLine`, `Write` (with composite format), `ReadLine`, `Read`, `Clear`, `ResetColor`, `Beep`, `ForegroundColor`, `BackgroundColor`, `Title`, `WindowWidth`, `WindowHeight`, `BufferWidth`, `BufferHeight`, `OutputEncoding`, `InputEncoding`, `IsOutputRedirected`, `IsInputRedirected`, `IsErrorRedirected`, `KeyAvailable`, `CursorVisible` | `ReadKey`, `SetCursorPosition` (accepted without effect), `OpenStandardInput`, `OpenStandardOutput`, `CancelKeyPress`, `SetOut`, `SetIn` |
| `System.DateTime` | `Now`, `UtcNow`, `Today`, `MinValue`, `MaxValue`, `UnixEpoch`, constructors (ticks, y/m/d, y/m/d/h/m/s, with milliseconds and `DateTimeKind`), `Year`, `Month`, `Day`, `Hour`, `Minute`, `Second`, `Millisecond`, `Microsecond`, `Nanosecond`, `Ticks`, `DayOfWeek`, `DayOfYear`, `Date`, `TimeOfDay`, `Kind`, `Add`, `AddDays`, `AddHours`, `AddMinutes`, `AddSeconds`, `AddMilliseconds`, `AddMicroseconds`, `AddMonths`, `AddYears`, `AddTicks`, `Subtract`, `ToString` (standard formats `d D f F g G m M o O r R s t T u U y Y`, custom formats, culture), `ToShortDateString`, `ToLongDateString`, `ToShortTimeString`, `ToLongTimeString`, `ToUniversalTime`, `ToLocalTime`, `ToFileTime`, `ToFileTimeUtc`, `ToOADate`, `IsDaylightSavingTime`, `CompareTo`, `Equals`, `Parse`, `ParseExact` (one format or an array), `TryParse`, `TryParseExact`, `DaysInMonth`, `IsLeapYear`, `Compare`, `SpecifyKind`, `FromFileTime`, `FromFileTimeUtc`, `FromOADate`, `op_Addition`, `op_Subtraction` | `GetDateTimeFormats`, `ToBinary`, `FromBinary`, `Deconstruct`, `DateTimeStyles` other than `AdjustToUniversal`, `AssumeLocal`, `AssumeUniversal`, `RoundtripKind`, calendars other than Gregorian, parsing of month and day names in languages other than the supported cultures |
| `System.DateTimeOffset` | `Now`, `UtcNow`, `UnixEpoch`, `MinValue`, `MaxValue`, constructors (`DateTime`, `DateTime` with offset, ticks with offset, y/m/d/h/m/s with offset), `FromUnixTimeSeconds`, `FromUnixTimeMilliseconds`, `Parse`, `TryParse`, `Compare`, `Year` to `Millisecond`, `Ticks`, `UtcTicks`, `DayOfWeek`, `DayOfYear`, `DateTime`, `UtcDateTime`, `LocalDateTime`, `Date`, `TimeOfDay`, `Offset`, `Add*`, `Subtract`, `ToUnixTimeSeconds`, `ToUnixTimeMilliseconds`, `ToUniversalTime`, `ToLocalTime`, `ToOffset`, `ToString`, `CompareTo`, `Equals`, `EqualsExact` | `ParseExact`, `TryParseExact`, `FromFileTime`, `ToFileTime`, `AddMicroseconds` |
| `System.TimeSpan` | `Zero`, `MaxValue`, `MinValue`, `TicksPerSecond` and the other tick constants, constructors (ticks, h/m/s, d/h/m/s, d/h/m/s/ms), `FromDays`, `FromHours`, `FromMinutes`, `FromSeconds`, `FromMilliseconds`, `FromMicroseconds`, `FromTicks`, `Parse`, `TryParse`, `ParseExact` (standard `c` form only), `Compare`, `Days`, `Hours`, `Minutes`, `Seconds`, `Milliseconds`, `Microseconds`, `Nanoseconds`, `Ticks`, `Total*`, `Add`, `Subtract`, `Multiply`, `Divide`, `Negate`, `Duration`, `ToString` (`c`, `g`, `G`, custom), `CompareTo`, `Equals` | `ParseExact` with custom formats, `TimeSpanStyles` |
| `System.Guid` | `Empty`, `new()`, `new(string)`, `new(byte[])`, `NewGuid`, `Parse`, `ParseExact` (any form), `TryParse`, `TryParseExact`, `ToString` (`D N B P X`), `ToByteArray`, `Equals`, `CompareTo`, conversion from text | `CreateVersion7` with a time stamp, `new(int, short, short, byte[])` |
| `System.Version` | constructors (text, two to four numbers), `Major`, `Minor`, `Build`, `Revision`, `MajorRevision`, `MinorRevision`, `Parse`, `TryParse`, `ToString`, `ToString(fieldCount)`, `CompareTo`, `Equals` | `TryFormat`, `ISpanParsable` members |
| `System.Management.Automation.SemanticVersion` | text and number constructors, `Major`, `Minor`, `Patch`, `PreReleaseLabel`, `BuildLabel`, `Parse`, `TryParse`, `ToString`, `CompareTo`, `Equals` | `Deconstruct` |
| `System.Uri` | text constructors with `UriKind`, base and relative constructor, `Scheme`, `Host`, `DnsSafeHost`, `Port`, `IsDefaultPort`, `AbsolutePath`, `LocalPath`, `AbsoluteUri`, `PathAndQuery`, `Query`, `Fragment`, `Authority`, `UserInfo`, `Segments`, `OriginalString`, `IsAbsoluteUri`, `IsFile`, `IsLoopback`, `GetLeftPart`, `MakeRelativeUri`, `IsBaseOf`, `Equals`, `ToString`, `EscapeDataString`, `UnescapeDataString`, `EscapeUriString`, `IsWellFormedUriString`, `TryCreate`, `CheckSchemeName`, the `UriScheme*` constants | internationalized host names, `GetComponents`, `HexEscape`, `IsHexDigit`, `FromHex`, `UriCreationOptions` |
| `System.UriBuilder` | constructors (empty, text, `Uri`, scheme and host, with port and path), `Scheme`, `Host`, `Port`, `Path`, `Query`, `Fragment`, `UserName`, `Password`, `Uri`, `ToString` | `Equals` for two builders |
| `System.StringComparer` | `Ordinal`, `OrdinalIgnoreCase`, `InvariantCulture`, `InvariantCultureIgnoreCase`, `CurrentCulture`, `CurrentCultureIgnoreCase`, `Compare`, `Equals`, `GetHashCode` | `Create`, `FromComparison` |

## Text

| Type | Implemented | Not implemented |
|---|---|---|
| `System.Text.StringBuilder` | constructors (empty, text, capacity), `Length` (get and set), `Capacity`, `MaxCapacity`, indexer, `Append` (value, repeat count, substring), `AppendLine`, `AppendFormat`, `AppendJoin`, `Insert`, `Remove`, `Replace`, `Clear`, `ToString` (also range), `EnsureCapacity`, `Equals` | `GetChunks`, `CopyTo`, `AppendInterpolatedStringHandler` |
| `System.Text.Encoding` and `UTF8Encoding` | `UTF8`, `ASCII`, `Unicode`, `BigEndianUnicode`, `UTF32`, `Latin1`, `Default`, `GetEncoding` (name, code page; windows-125x, ISO 8859, KOI8, CJK pages through `encoding_rs`), `Convert`, `WebName`, `BodyName`, `HeaderName`, `EncodingName`, `CodePage`, `IsSingleByte`, `GetBytes` (text, `char[]`, range), `GetString` (whole, range), `GetChars`, `GetByteCount`, `GetCharCount`, `GetMaxByteCount`, `GetMaxCharCount`, `GetPreamble`, `Clone`, `new UTF8Encoding(bom, throw)` | `Encoder`, `Decoder`, `EncoderFallback`, `RegisterProvider` (accepted without effect), encoding of text to UTF-16 or UTF-32 with the throwing fallback |
| `System.Text.RegularExpressions.Regex` | constructors (pattern, options), `IsMatch`, `Match` (also with start and length), `Matches`, `Replace` (text with `$1`, `${name}`, `$0`, `$&`, `` $` ``, `$'`, `$+`, `$_`, `$$`, and a script block as `MatchEvaluator`, count, start), `Split`, `GetGroupNames`, `GetGroupNumbers`, `GroupNameFromNumber`, `GroupNumberFromName`, `Options`, static `Escape`, `Unescape`, `IsMatch`, `Match`, `Matches`, `Replace`, `Split`, conversion from text | `RightToLeft`, balancing groups, character class subtraction, `\G`, `\p{IsXxx}` block names, `ECMAScript` and `NonBacktracking` semantics, match timeouts, `EnumerateMatches`, `Count` |
| `Match`, `Group`, `Capture` | `Success`, `Value`, `Index`, `Length`, `Name`, `Groups`, `Captures` (one capture per group), `NextMatch`, `Result`, `ToString` | `Synchronized`, several captures per group |
| `MatchCollection`, `GroupCollection`, `CaptureCollection` | `Count`, indexer by number and name, enumeration, `CopyTo`, `ContainsKey`, `Keys`, `Values` | `TryGetValue` |

## Globalization

| Type | Implemented | Not implemented |
|---|---|---|
| `System.Globalization.CultureInfo` | `InvariantCulture`, `CurrentCulture` (get and set), `CurrentUICulture`, `InstalledUICulture`, `GetCultureInfo`, `CreateSpecificCulture`, constructor, `Name`, `DisplayName`, `EnglishName`, `NativeName`, `IetfLanguageTag`, `TwoLetterISOLanguageName`, `LCID`, `IsNeutralCulture`, `TextInfo`, `NumberFormat`, `DateTimeFormat`, `Clone`, `Equals` | cultures other than the six listed above, `CompareInfo`, `Calendar`, `Parent`, `GetCultures` |
| `TextInfo` | `CultureName`, `ListSeparator`, `IsRightToLeft`, `ToLower`, `ToUpper`, `ToTitleCase` | `ToUpper` with culture-specific special casing (Turkish) |
| `NumberFormatInfo` | `CurrentInfo`, `InvariantInfo`, separators, `CurrencySymbol`, `PercentSymbol`, signs, digit counts, `NaNSymbol`, infinity symbols | patterns, `CurrencyNegativePattern`, custom instances |
| `DateTimeFormatInfo` | `CurrentInfo`, `InvariantInfo`, month and day names (full and abbreviated), date and time patterns, designators, separators, `FirstDayOfWeek` | `Calendar`, `GetAllDateTimePatterns` |

## IO

| Type | Implemented | Not implemented |
|---|---|---|
| `System.IO.Path` | `DirectorySeparatorChar`, `AltDirectorySeparatorChar`, `PathSeparator`, `VolumeSeparatorChar`, `Combine`, `Join`, `GetFileName`, `GetFileNameWithoutExtension`, `GetExtension`, `GetDirectoryName`, `GetFullPath`, `GetPathRoot`, `IsPathRooted`, `IsPathFullyQualified`, `HasExtension`, `EndsInDirectorySeparator`, `TrimEndingDirectorySeparator`, `ChangeExtension`, `GetRelativePath`, `GetRandomFileName`, `GetTempPath`, `GetTempFileName`, `GetInvalidFileNameChars`, `GetInvalidPathChars` | `Exists`, `TryJoin`, span overloads |
| `System.IO.File` | `Exists`, `ReadAllText`, `ReadAllLines`, `ReadAllBytes`, `ReadLines`, `WriteAllText`, `WriteAllLines`, `WriteAllBytes`, `AppendAllText`, `AppendAllLines`, `Copy`, `Move`, `Delete`, `Create`, `Open`, `OpenRead`, `OpenWrite`, `OpenText`, `CreateText`, `AppendText`, `GetLastWriteTime(Utc)`, `GetCreationTime(Utc)`, `GetLastAccessTime(Utc)`, `GetAttributes` | `SetAttributes`, `SetLastWriteTime` and the other setters, `Replace`, `Encrypt`, `Decrypt`, `ReadAllTextAsync` and the other async forms (the synchronous result is returned), `CreateSymbolicLink`, `GetUnixFileMode` |
| `System.IO.Directory` | `Exists`, `CreateDirectory`, `Delete`, `GetFiles`, `GetDirectories`, `GetFileSystemEntries`, `EnumerateFiles`, `EnumerateDirectories`, `EnumerateFileSystemEntries`, `GetCurrentDirectory`, `GetParent`, `Move`, `GetDirectoryRoot`, `GetLogicalDrives`, `GetLastWriteTime(Utc)`, `GetCreationTime(Utc)`, `GetLastAccessTime(Utc)` | `SetCurrentDirectory` (raises `NotSupportedException`), `EnumerationOptions`, time setters |
| `FileInfo`, `DirectoryInfo` | `Name`, `FullName`, `Extension`, `Exists`, `Length`, `IsReadOnly`, `Attributes`, the six time properties, `DirectoryName`, `Directory`, `Parent`, `Root`, `Delete`, `CopyTo`, `MoveTo`, `Create`, `CreateSubdirectory`, `GetFiles`, `GetDirectories`, `GetFileSystemInfos`, `EnumerateFiles`, `EnumerateDirectories`, `Open`, `OpenRead`, `OpenWrite`, `OpenText`, `CreateText`, `AppendText`, `Refresh`, `ToString` | setters of times and attributes, `Replace`, `LinkTarget`, `CreateAsSymbolicLink` |
| `System.IO.DriveInfo` | constructor, `GetDrives`, `Name`, `RootDirectory`, `DriveType`, `IsReady`, `TotalSize`, `TotalFreeSpace`, `AvailableFreeSpace`, `DriveFormat`, `VolumeLabel` | setting the label |
| `Stream`, `FileStream`, `MemoryStream` | constructors (path with mode and access; empty, bytes, capacity), `CanRead`, `CanWrite`, `CanSeek`, `Length`, `Position`, `Name`, `Read`, `ReadByte`, `Write`, `WriteByte`, `Seek`, `SetLength`, `Flush`, `Close`, `Dispose`, `CopyTo`, `ToArray`, `GetBuffer`, `WriteTo` | `FileShare` locking, `FileOptions`, async methods, `Lock`, `Unlock`, `ReadTimeout` |
| `StreamReader`, `StringReader`, `TextReader` (`Console.In`) | constructors (path, stream, encoding, detect marks), `ReadLine`, `ReadToEnd`, `Read`, `Peek`, `EndOfStream`, `BaseStream`, `CurrentEncoding`, `Close`, `Dispose` | async methods, `ReadBlock`, `DiscardBufferedData` |
| `StreamWriter`, `StringWriter`, `TextWriter` (`Console.Out`, `Console.Error`) | constructors (path, append flag, encoding, stream), `Write`, `WriteLine` (with composite format), `Flush`, `Close`, `Dispose`, `NewLine`, `Encoding`, `BaseStream`, `GetStringBuilder`, `ToString` | `AutoFlush` (accepted), async methods |
| `BinaryReader`, `BinaryWriter` | constructors (stream, encoding), `ReadByte`, `ReadSByte`, `ReadBoolean`, `ReadInt16`, `ReadUInt16`, `ReadInt32`, `ReadUInt32`, `ReadInt64`, `ReadUInt64`, `ReadSingle`, `ReadDouble`, `ReadChar`, `ReadBytes`, `ReadString`, `PeekChar`, `Write` (every primitive, text, byte array, range), `Flush`, `Seek`, `Close`, `BaseStream` | `ReadDecimal`, `Read7BitEncodedInt`, `Write7BitEncodedInt` |
| `FileMode`, `FileAccess`, `FileShare`, `SearchOption`, `SeekOrigin`, `FileAttributes`, `DriveType` | all values | |

## Collections

| Type | Implemented | Not implemented |
|---|---|---|
| `System.Collections.Hashtable`, `Specialized.OrderedDictionary` (the hashtable value of the runtime) | constructors (empty, comparer, source), `Count`, `Keys`, `Values`, `IsFixedSize`, `IsReadOnly`, `IsSynchronized`, `SyncRoot`, `Add`, `Remove`, `Clear`, `Clone`, `Contains`, `ContainsKey`, `ContainsValue`, `CopyTo`, `GetEnumerator`, `Insert` and `RemoveAt` (ordered) | `GetObjectData`, serialization, enumeration in hash order (entries keep insertion order) |
| `System.Collections.ArrayList` | constructors (empty, capacity, source), `Add`, `AddRange`, `Insert`, `InsertRange`, `Remove`, `RemoveAt`, `RemoveRange`, `Clear`, `Contains`, `IndexOf`, `LastIndexOf`, `Sort`, `Reverse`, `ToArray`, `GetRange`, `CopyTo`, `Count`, `Capacity`, indexer, `Clone`, `BinarySearch` | `Repeat`, `ReadOnly`, `FixedSize`, `Synchronized`, `SetRange` |
| `Queue`, `Stack`, `SortedList` (non-generic) | `Enqueue`, `Dequeue`, `Peek`, `Push`, `Pop`, `Clear`, `Contains`, `ToArray`, `CopyTo`, `Count`; the sorted list keeps its keys ordered and offers `Add`, `Remove`, `ContainsKey`, `GetKey`, `GetByIndex`, `IndexOfKey`, `RemoveAt`, `Keys`, `Values` | `Synchronized`, `IndexOfValue`, `SetByIndex` |
| `Generic.List[T]`, `ObjectModel.Collection[T]` | constructors (empty, capacity, source), `Add`, `AddRange`, `Insert`, `InsertRange`, `Remove`, `RemoveAt`, `RemoveRange`, `RemoveAll`, `Clear`, `Contains`, `IndexOf`, `LastIndexOf`, `Sort` (default or comparison script block), `Reverse`, `ToArray`, `GetRange`, `CopyTo`, `Find`, `FindAll`, `FindIndex`, `FindLast`, `FindLastIndex`, `Exists`, `TrueForAll`, `ForEach`, `BinarySearch`, `GetEnumerator`, `Count`, `Capacity`, indexer | `ConvertAll`, `AsReadOnly`, `Slice`, `Sort` with a comparer object, `CollectionsMarshal` |
| `Generic.Dictionary[K,V]`, `SortedDictionary[K,V]`, `SortedList[K,V]` | constructors (empty, capacity, source, comparer), `Add`, `TryAdd`, `Remove`, `Clear`, `ContainsKey`, `ContainsValue`, `TryGetValue`, `Keys`, `Values`, `Count`, indexer (get and set), `GetEnumerator` (pairs), `CopyTo`, `Clone`; sorted types keep keys ordered | `EnsureCapacity`, `GetAlternateLookup`, comparer objects other than `StringComparer` |
| `Generic.HashSet[T]` | constructors (empty, source, comparer), `Add`, `Remove`, `Contains`, `Clear`, `UnionWith`, `IntersectWith`, `ExceptWith`, `SymmetricExceptWith`, `IsSubsetOf`, `IsSupersetOf`, `IsProperSubsetOf`, `IsProperSupersetOf`, `SetEquals`, `Overlaps`, `RemoveWhere`, `CopyTo`, `Count` | `TryGetValue`, `TrimExcess` has no effect |
| `Generic.Queue[T]`, `Generic.Stack[T]` | `Enqueue`, `Dequeue`, `Peek`, `TryDequeue`, `TryPeek`, `Push`, `Pop`, `TryPop`, `Clear`, `Contains`, `ToArray`, `CopyTo`, `Count`, enumeration | `EnsureCapacity` |
| `Generic.LinkedList[T]`, `LinkedListNode[T]` | `AddFirst`, `AddLast`, `RemoveFirst`, `RemoveLast`, `Remove`, `Contains`, `Clear`, `Count`, `First`, `Last`, enumeration; the node exposes `Value` | `AddBefore`, `AddAfter`, `Find`, node links (`Next`, `Previous` are `$null`) |
| `Generic.KeyValuePair[K,V]`, `DictionaryEntry` | constructor, `Key`, `Value`, `ToString` | `Deconstruct` |
| `Func`, `Action`, `Predicate`, `Comparison`, `Converter`, `MatchEvaluator` | resolve for casts and generic arguments; a script block converts to them | invocation through `Invoke` |
| `System.Linq.Enumerable` | `Range`, `Repeat`, `Empty`, `Where`, `Select`, `SelectMany`, `First`, `FirstOrDefault`, `Last`, `LastOrDefault`, `Single`, `SingleOrDefault`, `Count`, `LongCount`, `Any`, `All`, `ToArray`, `ToList`, `ToHashSet`, `ToDictionary`, `Distinct`, `DistinctBy`, `OrderBy`, `OrderByDescending`, `Order`, `OrderDescending`, `Sum`, `Average`, `Max`, `Min`, `MaxBy`, `MinBy`, `Reverse`, `Skip`, `Take`, `SkipLast`, `TakeLast`, `SkipWhile`, `TakeWhile`, `Concat`, `Append`, `Prepend`, `Union`, `Intersect`, `Except`, `Zip`, `Contains`, `SequenceEqual`, `ElementAt`, `ElementAtOrDefault`, `DefaultIfEmpty`, `Aggregate`, `Cast`, `OfType`, `Chunk`, `AsEnumerable`; every method evaluates eagerly and returns an array | `GroupBy`, `Join`, `GroupJoin`, `ThenBy`, `ToLookup`, lazy evaluation, the index form of `Where` and `Select`, comparer arguments |
| Interfaces `IDisposable`, `IComparable`, `IConvertible`, `IFormattable`, `IFormatProvider`, `IEnumerable`, `IEnumerator`, `ICollection`, `IList`, `IDictionary` and the generic `IEnumerable[T]`, `ICollection[T]`, `IList[T]`, `IDictionary[K,V]` | resolve for casts, `-is` and generic arguments | members |

## Automation

| Type | Implemented | Not implemented |
|---|---|---|
| `System.Security.SecureString` | `new()`, `Length`, `AppendChar`, `Clear`, `Copy`, `Dispose`, `InsertAt`, `IsReadOnly`, `MakeReadOnly`, `RemoveAt`, `SetAt`; `new_secure_string` and `secure_string_text` for the cmdlets | encryption of the content in memory, the `char*` constructor |
| `System.Management.Automation.PSCredential`, `System.Net.NetworkCredential` | `PSCredential`: constructor, `UserName`, `Password`, `Empty`, `GetNetworkCredential`; `NetworkCredential`: constructors, `UserName`, `Domain`, `Password`, `SecurePassword` | `PSCredential` serialization, setters of `NetworkCredential` |
| `System.Management.Automation.WildcardPattern` | constructor, `Get`, `IsMatch`, `ToWql`, `Escape`, `Unescape`, `ContainsWildcardCharacters`, `WildcardOptions` | compiled matchers (the option is accepted) |
| `System.Management.Automation.Language.Parser`, `ScriptBlockAst` | `ParseInput`, `ParseFile` (tokens and errors as objects with `Kind`, `Text`, `Message`, `ErrorId`, positions), the tree object with `Extent.Text`, `GetScriptBlock`, `ToString` | the node classes of the tree, `Find`, `FindAll`, `Visit`, `ParamBlock`, `EndBlock` |
| Enums | `StringComparison`, `MidpointRounding`, `DayOfWeek`, `DateTimeKind`, `StringSplitOptions`, `ConsoleColor`, `Environment+SpecialFolder`, `Environment+SpecialFolderOption`, `EnvironmentVariableTarget`, `RegexOptions`, `NormalizationForm`, `NumberStyles`, `DateTimeStyles`, `UriKind`, `UriPartial`, `Base64FormattingOptions`, `GCCollectionMode`, `PlatformID`, `WildcardOptions`, `CipherMode`, `PaddingMode`, `Net.HttpStatusCode`, `Net.SecurityProtocolType`, `Net.Sockets.AddressFamily`, `Net.NetworkInformation.IPStatus`, `Diagnostics.ProcessWindowStyle`, `Xml.XmlNodeType` | other enums |

## Network

HTTP requests, name resolution and ping are the Nurt commands `http.request`,
`http.download`, `network.resolve` and `network.ping`, run through the system
gateway of the session: the zones, the consent and the effect report of the
engine apply as they do for the cmdlets. Without a gateway name resolution uses
the system resolver, HTTP uses `ureq` and ping and process start report that
the engine is needed. `Task` results are completed at once: the `...Async`
members run the request inside the call and a failure is raised by the call.

| Type | Implemented | Not implemented |
|---|---|---|
| `System.Net.IPAddress` | constructors (`byte[]`, `long`), `Parse`, `TryParse`, `IsLoopback`, `Any`, `Loopback`, `Broadcast`, `None`, `IPv6Any`, `IPv6Loopback`, `IPv6None`, `AddressFamily`, `GetAddressBytes`, `MapToIPv4`, `MapToIPv6`, `IsIPv6LinkLocal`, `IsIPv6Multicast`, `IsIPv4MappedToIPv6`, `ScopeId`, `Address`, `Equals`, `ToString`, cast from string | scope id parsing, `IsIPv6SiteLocal`, `IsIPv6Teredo`, span overloads |
| `System.Net.Dns` | `GetHostName`, `GetHostAddresses`, `GetHostEntry` (string and `IPAddress`), `GetHostAddressesAsync`, `GetHostEntryAsync`; `IPHostEntry` with `HostName`, `AddressList`, `Aliases` | reverse lookup (a name given as address is returned as the host name), cancellation tokens |
| `System.Net.WebUtility`, `System.Web.HttpUtility` | `UrlEncode`, `UrlDecode`, `HtmlEncode`, `HtmlDecode`, `UrlEncodeToBytes` (upper-case hex for `WebUtility`, lower-case for `HttpUtility`); the HTML entity table holds 25 names | the other `HttpUtility` members (`ParseQueryString`, `JavaScriptStringEncode`), the full HTML 4 entity table |
| `System.Net.WebClient` | `DownloadString`, `DownloadData`, `DownloadFile`, `UploadString`, `UploadData` (with an optional method), `DownloadStringTaskAsync`, `DownloadFileTaskAsync`, `Headers`, `ResponseHeaders`, `BaseAddress`, `Encoding`; `Credentials`, `Proxy` and `UseDefaultCredentials` are accepted and ignored; an answer of 400 or above raises `WebException` | event based members, `UploadFile`, `QueryString`, `OpenRead`, `OpenWrite` |
| `System.Net.Http.HttpClient`, `HttpClientHandler` | `GetAsync`, `PostAsync`, `PutAsync`, `PatchAsync`, `DeleteAsync`, `SendAsync`, `Send`, `GetStringAsync`, `GetByteArrayAsync`, `DefaultRequestHeaders`, `Timeout`, `BaseAddress`, `CancelPendingRequests`; handler: `AllowAutoRedirect`, `ServerCertificateCustomValidationCallback` (the dangerous validator or any script block turns verification off) | `GetStreamAsync`, `HttpCompletionOption`, cancellation tokens, cookies, proxies, credentials, HTTP version selection |
| `HttpRequestMessage`, `HttpResponseMessage`, `HttpMethod`, `HttpContent`, `StringContent`, `ByteArrayContent`, `FormUrlEncodedContent`, `AuthenticationHeaderValue`, header collections | message and content members that scripts use: `Method`, `RequestUri`, `Headers`, `Content`, `StatusCode`, `IsSuccessStatusCode`, `ReasonPhrase`, `EnsureSuccessStatusCode`, `ReadAsStringAsync`, `ReadAsByteArrayAsync`, `ReadAsStreamAsync`; headers: `Add`, `Set`, `Remove`, `Contains`, `GetValues`, `TryAddWithoutValidation`, `Count`, `AllKeys`, `Authorization`, `ContentType`, `ContentLength`, indexer | `MultipartFormDataContent`, `StreamContent`, typed header properties other than the three named |
| `System.Net.ServicePointManager` | `SecurityProtocol`, `Expect100Continue`, `DefaultConnectionLimit`, `CheckCertificateRevocationList` (stored), `ServerCertificateValidationCallback` (a script block turns verification off for every HTTP type) | `FindServicePoint` |
| `System.Net.Sockets.TcpClient`, `NetworkStream` | constructors, `Connect`, `ConnectAsync`, `GetStream`, `Close`, `Connected`, `ReceiveTimeout`, `SendTimeout`; stream: `Read`, `Write`, `Flush`, `Close`; the host name goes through the gateway as `network.resolve`, the socket is opened by the library (the engine has no command for a raw socket) | `Available`, `Client`, `TcpListener`, `UdpClient`, `StreamReader` over a network stream |
| `System.Net.NetworkInformation.Ping`, `PingReply` | `Send(host)`, `Send(host, timeout)`, `SendPingAsync`, `Status`, `RoundtripTime`, `Address` | `PingOptions`, the buffer overloads, `PingReply.Options` |

## Cryptography

Hashes, HMAC and PBKDF2 are implemented over the RustCrypto hash crates;
AES runs ECB, CBC and GCM over the `aes` crate with the padding schemes in
this crate. Only 12-byte GCM nonces are accepted.

| Type | Implemented | Not implemented |
|---|---|---|
| `MD5`, `SHA1`, `SHA256`, `SHA384`, `SHA512` and the `Managed` and `CryptoServiceProvider` names, `HashAlgorithm` | `new`, `Create`, `Create(name)`, `HashData`, `ComputeHash` (array, range, stream), `Hash`, `HashSize`, `Initialize`, `Clear` | `TransformBlock` on a hash, `ComputeHashAsync`, `TryComputeHash`, `SHA3`, `SHA256Cng` |
| `HMACMD5`, `HMACSHA1`, `HMACSHA256`, `HMACSHA384`, `HMACSHA512` | constructors (empty and key), `HashData`, `ComputeHash`, `Key`, `Hash`, `HashSize`, `HashName` | `HMACSHA3`, `TryHashData`, streaming overloads |
| `HashAlgorithmName` | `MD5`, `SHA1`, `SHA256`, `SHA384`, `SHA512`, `Name`, constructor, `Equals` | |
| `RandomNumberGenerator`, `RNGCryptoServiceProvider` | `Create`, `Fill`, `GetBytes`, `GetNonZeroBytes`, `GetInt32` (one and two bounds) | `GetItems`, `Shuffle`, `GetString` |
| `Rfc2898DeriveBytes` | constructors (string password with byte salt and iterations, with a salt size, with a hash name), `GetBytes`, `Reset`, `Pbkdf2`, `IterationCount`, `Salt`, `HashAlgorithm` | `CryptDeriveKey`, `Pbkdf2` with a `string` password or salt overloads |
| `Aes`, `AesManaged`, `AesCryptoServiceProvider` | `Create`, `Key`, `IV`, `KeySize`, `BlockSize`, `Mode` (CBC, ECB), `Padding` (None, PKCS7, Zeros, ANSIX923, ISO10126), `GenerateKey`, `GenerateIV`, `CreateEncryptor`, `CreateDecryptor` (with and without key and IV), `EncryptCbc`, `DecryptCbc`, `EncryptEcb`, `DecryptEcb`, `Clear`; transform: `TransformBlock`, `TransformFinalBlock` | CFB, OFB and CTS modes, `FeedbackSize` other than the block size, `CryptoStream`, `TryEncrypt*` |
| `AesGcm` | constructor (key, with a tag size of 12 to 16), `Encrypt`, `Decrypt` with and without associated data | nonces other than 12 bytes, span overloads, `AesCcm`, `ChaCha20Poly1305` |
| `X509Certificates.X509Certificate2` | constructors from a path or bytes (DER or PEM), `Subject`, `Issuer`, `SerialNumber`, `Thumbprint` (SHA-1), `Version`, `NotBefore`, `NotAfter`, `HasPrivateKey` (always false), `RawData`, `GetRawCertData`, `Export`, `GetCertHashString`, `GetSerialNumberString`, `ToString` | PKCS#12 and private keys (reported as not supported), chain building, `Verify`, extensions, `X509Store`, `PublicKey` |

## Xml

The parser and the tree are written for this crate. A node object is a handle
to a record of a shared tree, so edits show through every handle. `[xml]` is
the cast to `XmlDocument`. The adapter of PowerShell lets `$xml.root.child` read
a child element (its text when it holds only text) or an attribute, and
`$xml.root.child = 'text'` set the text of a child.

| Type | Implemented | Not implemented |
|---|---|---|
| `System.Xml.XmlDocument`, `XmlNode`, `XmlElement`, `XmlAttribute`, `XmlText`, `XmlCDataSection`, `XmlComment`, `XmlDeclaration`, `XmlProcessingInstruction` | `LoadXml`, `Load(path)`, `Save(path)` (indented, with a declaration), `PreserveWhitespace`, `CreateElement`, `CreateAttribute`, `CreateTextNode`, `CreateComment`, `CreateCDataSection`, `CreateXmlDeclaration`, `CreateProcessingInstruction`, `ImportNode`, `AppendChild`, `PrependChild`, `InsertBefore`, `InsertAfter`, `RemoveChild`, `ReplaceChild`, `RemoveAll`, `CloneNode`, `GetAttribute`, `SetAttribute`, `HasAttribute`, `RemoveAttribute`, `GetAttributeNode`, `SetAttributeNode`, `GetElementsByTagName`, `SelectNodes`, `SelectSingleNode`, `Name`, `LocalName`, `Prefix`, `NamespaceURI`, `InnerText`, `InnerXml`, `OuterXml`, `Value`, `NodeType`, `ChildNodes`, `Attributes`, `FirstChild`, `LastChild`, `ParentNode`, `NextSibling`, `PreviousSibling`, `OwnerDocument`, `DocumentElement`, `HasChildNodes`, `IsEmpty` | document type declarations (skipped, never expanded), entity declarations, `Load` from a stream or reader, `Save` to a stream or writer, `Validate`, schemas, `XmlNamespaceManager`, `CreateNavigator`, `XmlReader`, `XmlWriter`, `System.Xml.Linq` |
| `XmlNodeList`, `XmlAttributeCollection` | `Count`, `Item`, indexers (position and name), `GetNamedItem`, enumeration | live lists: a list is a snapshot |
| XPath 1.0 (`SelectNodes`, `SelectSingleNode`) | the axes `child`, `attribute`, `descendant`, `descendant-or-self`, `parent`, `ancestor`, `ancestor-or-self`, `self`, `following`, `following-sibling`, `preceding`, `preceding-sibling`; node tests; predicates; unions; the operators `or`, `and`, `=`, `!=`, `<`, `<=`, `>`, `>=`, `+`, `-`, `*`, `div`, `mod`; the functions `last`, `position`, `count`, `sum`, `name`, `local-name`, `string`, `concat`, `starts-with`, `ends-with`, `contains`, `substring`, `substring-before`, `substring-after`, `string-length`, `normalize-space`, `translate`, `upper-case`, `lower-case`, `not`, `true`, `false`, `boolean`, `number`, `floor`, `ceiling`, `round` | namespace managers (a prefix in an expression is matched as written), variables, `id`, `lang`, `namespace-uri`, `generate-id`, XPath 2.0 |

## Diagnostics and threading

| Type | Implemented | Not implemented |
|---|---|---|
| `System.Diagnostics.Process`, `ProcessStartInfo` | `Start` (info, file, file and arguments), `Start()`, `GetCurrentProcess`, `GetProcessById`, `GetProcessesByName`, `GetProcesses`, `Id`, `ProcessName`, `HasExited`, `ExitCode`, `StartTime`, `ExitTime`, `StartInfo`, `WaitForExit` (with and without a timeout), `Kill`, `StandardOutput`, `StandardError`, `StandardInput`; start info: `FileName`, `Arguments` (split by the Windows rules), `ArgumentList`, `WorkingDirectory`, `UseShellExecute`, `RedirectStandard*`, `CreateNoWindow`, `Verb` (`open` only), `WindowStyle`, `Environment`, `EnvironmentVariables` | events (`OutputDataReceived`, `Exited`), `BeginOutputReadLine`, `WaitForExitAsync`, `Modules`, `Threads`, memory counters, `MainWindowHandle`, `PriorityClass`, `Kill(true)` of a tree, credentials; a process with redirected output runs inside `Start`; a process with redirected input runs at the first read of a result |
| `System.Diagnostics.Stopwatch` | constructor, `StartNew`, `Start`, `Stop`, `Reset`, `Restart`, `IsRunning`, `Elapsed`, `ElapsedMilliseconds`, `ElapsedTicks`, `GetTimestamp`, `Frequency`, `IsHighResolution`, `ToString` | `GetElapsedTime` |
| `System.Threading.Thread`, `Interlocked`, `Tasks.Task` | `Thread.Sleep` (milliseconds or `TimeSpan`, interruptible), `Thread.Yield`; `Interlocked.Increment`, `Decrement`, `Add`, `Exchange`, `CompareExchange`, `Read` on `[ref]` arguments; `Task.FromResult`, `CompletedTask`, `WhenAll`, `WaitAll`, `WaitAny`, `Delay`; task members `Result`, `IsCompleted`, `IsFaulted`, `IsCanceled`, `Status`, `Wait`, `GetAwaiter().GetResult()` | new threads, `Task.Run`, `Mutex`, `Monitor`, `SemaphoreSlim`, `CancellationToken`, `ThreadPool`, `Timer` |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
