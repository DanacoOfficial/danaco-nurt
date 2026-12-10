// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::table
// Responsibility:   The table of emulated types.
// Dependencies:     nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The table of emulated types: one row per full name.

use nurt_ps_runtime::types::TypeKind;

use crate::array::ArrayModule;
use crate::base::{Entry, Module};
use crate::collections::{
    CollectionModule, ComparerModule, DelegateModule, HashtableModule, NodeModule, PairModule,
};
use crate::crypto::{
    AesModule, CertificateModule, DeriveModule, GcmModule, HashBaseModule, HashKind, HashModule,
    HashNameModule, HmacModule, RandomModule as CryptoRandomModule, TransformModule,
};
use crate::culture::{CultureModule, DateFormatModule, NumberFormatModule, TextInfoModule};
use crate::datetime::{DateTimeModule, DateTimeOffsetModule, TimeSpanModule};
use crate::diag::{
    InputWriterModule, InterlockedModule, ProcessModule, StartInfoModule, StopwatchModule,
    TaskModule, ThreadModule,
};
use crate::enums::{self as e, EnumBaseModule, EnumModule};
use crate::files::{DirectoryModule, DriveModule, FileModule, InfoModule};
use crate::http::{
    AuthenticationModule, ClientModule, ContentModule, HandlerModule, HeadersModule, MethodModule,
    RequestMessageModule, ResponseMessageModule, WebClientModule,
};
use crate::ident::{GuidModule, SemVerModule, UriBuilderModule, UriModule, VersionModule};
use crate::io::{
    BinaryReaderModule, BinaryWriterModule, ConsoleReaderModule, ReaderModule, StreamModule,
    WriterModule,
};
use crate::linq::EnumerableModule;
use crate::mathconv::{BitConverterModule, ConvertModule, MathModule, RandomModule};
use crate::misc::{DefaultModule, EnumerableInterface, ObjectModule};
use crate::net::{
    DnsModule, HostEntryModule, IpModule, NetworkStreamModule, PingModule, ReplyModule,
    ServicePointModule, TcpModule, UtilityModule,
};
use crate::number::{BigModule, BoolModule, CharModule, NumKind, NumModule};
use crate::path::PathModule;
use crate::psmisc::{
    AstModule, CredentialModule, NetworkCredentialModule, ParserModule, SecureStringModule,
    WildcardModule,
};
use crate::regex::{CollectionModule as RegexCollection, GroupModule, MatchModule, RegexModule};
use crate::string::StringModule;
use crate::sys::{ConsoleModule, EnvironmentModule, GcModule, OperatingSystemModule};
use crate::text::{EncodingModule, StringBuilderModule, Utf8EncodingModule};
use crate::xml::XmlModule;

/// Builds the table entry from its description.
const fn row(
    name: &'static str,
    kind: TypeKind,
    base: &'static str,
    interfaces: &'static [&'static str],
    module: &'static dyn Module,
) -> Entry {
    Entry {
        name,
        kind,
        base,
        interfaces,
        module,
    }
}

/// Builds the entry of a class.
const fn class(name: &'static str, module: &'static dyn Module) -> Entry {
    row(name, TypeKind::Class, "System.Object", &[], module)
}

/// Builds the entry of a class with the interfaces.
const fn class_with(
    name: &'static str,
    interfaces: &'static [&'static str],
    module: &'static dyn Module,
) -> Entry {
    row(name, TypeKind::Class, "System.Object", interfaces, module)
}

/// Builds the entry of a value type with the interfaces.
const fn value_type(
    name: &'static str,
    interfaces: &'static [&'static str],
    module: &'static dyn Module,
) -> Entry {
    row(
        name,
        TypeKind::ValueType,
        "System.ValueType",
        interfaces,
        module,
    )
}

/// Builds the entry of an interface.
const fn interface(name: &'static str, module: &'static dyn Module) -> Entry {
    row(name, TypeKind::Interface, "", &[], module)
}

/// Builds the entry of an enumeration.
const fn enumeration(name: &'static str, module: &'static dyn Module) -> Entry {
    row(name, TypeKind::Enum, "System.Enum", &[], module)
}

const NUMERIC: &[&str] = &[
    "System.IComparable",
    "System.IFormattable",
    "System.IConvertible",
];
const LIST: &[&str] = &[
    "System.Collections.IEnumerable",
    "System.Collections.ICollection",
    "System.Collections.IList",
];
const DICT: &[&str] = &[
    "System.Collections.IEnumerable",
    "System.Collections.ICollection",
    "System.Collections.IDictionary",
];
const STREAM: &[&str] = &["System.IDisposable"];
const HASH_BASE: &str = "System.Security.Cryptography.HashAlgorithm";
const XML_BASE: &str = "System.Xml.XmlNode";
const TRANSFORM: &[&str] = &[
    "System.Security.Cryptography.ICryptoTransform",
    "System.IDisposable",
];

/// Builds the entry of a hash algorithm class.
const fn hash_row(name: &'static str, module: &'static dyn Module) -> Entry {
    row(name, TypeKind::Class, HASH_BASE, STREAM, module)
}

/// Builds the entry of an XML class.
const fn xml_row(name: &'static str) -> Entry {
    row(name, TypeKind::Class, XML_BASE, &[], &XmlModule)
}

/// Builds the entry of an HTTP class.
const fn http_row(name: &'static str, module: &'static dyn Module) -> Entry {
    row(
        name,
        TypeKind::Class,
        "System.Net.Http.HttpContent",
        STREAM,
        module,
    )
}

/// Every emulated type.
pub(crate) static TABLE: &[Entry] = &[
    class("System.Object", &ObjectModule),
    row(
        "System.ValueType",
        TypeKind::Class,
        "System.Object",
        &[],
        &DefaultModule,
    ),
    row(
        "System.Enum",
        TypeKind::Class,
        "System.ValueType",
        &[],
        &EnumBaseModule,
    ),
    value_type("System.Void", &[], &DefaultModule),
    value_type("System.Boolean", &["System.IComparable"], &BoolModule),
    value_type("System.Byte", NUMERIC, &NumModule(NumKind::Byte)),
    value_type("System.SByte", NUMERIC, &NumModule(NumKind::SByte)),
    value_type("System.Int16", NUMERIC, &NumModule(NumKind::Int16)),
    value_type("System.UInt16", NUMERIC, &NumModule(NumKind::UInt16)),
    value_type("System.Int32", NUMERIC, &NumModule(NumKind::Int32)),
    value_type("System.UInt32", NUMERIC, &NumModule(NumKind::UInt32)),
    value_type("System.Int64", NUMERIC, &NumModule(NumKind::Int64)),
    value_type("System.UInt64", NUMERIC, &NumModule(NumKind::UInt64)),
    value_type("System.Single", NUMERIC, &NumModule(NumKind::Single)),
    value_type("System.Double", NUMERIC, &NumModule(NumKind::Double)),
    value_type("System.Decimal", NUMERIC, &NumModule(NumKind::Decimal)),
    value_type("System.Numerics.BigInteger", NUMERIC, &BigModule),
    value_type("System.Char", &["System.IComparable"], &CharModule),
    class_with(
        "System.String",
        &["System.IComparable", "System.Collections.IEnumerable"],
        &StringModule,
    ),
    class_with("System.Array", LIST, &ArrayModule),
    class("System.Math", &MathModule),
    class("System.Convert", &ConvertModule),
    class("System.BitConverter", &BitConverterModule),
    class("System.Random", &RandomModule),
    class("System.GC", &GcModule),
    class("System.Environment", &EnvironmentModule),
    class("System.OperatingSystem", &OperatingSystemModule),
    class("System.Console", &ConsoleModule),
    value_type(
        "System.DateTime",
        &["System.IComparable", "System.IFormattable"],
        &DateTimeModule,
    ),
    value_type(
        "System.DateTimeOffset",
        &["System.IComparable", "System.IFormattable"],
        &DateTimeOffsetModule,
    ),
    value_type(
        "System.TimeSpan",
        &["System.IComparable", "System.IFormattable"],
        &TimeSpanModule,
    ),
    value_type(
        "System.Guid",
        &["System.IComparable", "System.IFormattable"],
        &GuidModule,
    ),
    class_with("System.Version", &["System.IComparable"], &VersionModule),
    class_with(
        "System.Management.Automation.SemanticVersion",
        &["System.IComparable"],
        &SemVerModule,
    ),
    class("System.Uri", &UriModule),
    class("System.UriBuilder", &UriBuilderModule),
    class("System.StringComparer", &ComparerModule),
    class("System.Text.StringBuilder", &StringBuilderModule),
    class("System.Text.Encoding", &EncodingModule),
    row(
        "System.Text.UTF8Encoding",
        TypeKind::Class,
        "System.Text.Encoding",
        &[],
        &Utf8EncodingModule,
    ),
    class("System.Text.RegularExpressions.Regex", &RegexModule),
    class("System.Text.RegularExpressions.Match", &MatchModule),
    class("System.Text.RegularExpressions.Group", &GroupModule),
    class("System.Text.RegularExpressions.Capture", &GroupModule),
    class_with(
        "System.Text.RegularExpressions.MatchCollection",
        LIST,
        &RegexCollection,
    ),
    class_with(
        "System.Text.RegularExpressions.GroupCollection",
        LIST,
        &RegexCollection,
    ),
    class_with(
        "System.Text.RegularExpressions.CaptureCollection",
        LIST,
        &RegexCollection,
    ),
    class("System.Globalization.CultureInfo", &CultureModule),
    class("System.Globalization.TextInfo", &TextInfoModule),
    class("System.Globalization.NumberFormatInfo", &NumberFormatModule),
    class("System.Globalization.DateTimeFormatInfo", &DateFormatModule),
    class("System.IO.Path", &PathModule),
    class("System.IO.File", &FileModule),
    class("System.IO.Directory", &DirectoryModule),
    class("System.IO.FileInfo", &InfoModule),
    class("System.IO.DirectoryInfo", &InfoModule),
    class("System.IO.DriveInfo", &DriveModule),
    class_with("System.IO.Stream", STREAM, &StreamModule),
    row(
        "System.IO.FileStream",
        TypeKind::Class,
        "System.IO.Stream",
        STREAM,
        &StreamModule,
    ),
    row(
        "System.IO.MemoryStream",
        TypeKind::Class,
        "System.IO.Stream",
        STREAM,
        &StreamModule,
    ),
    class_with("System.IO.TextReader", STREAM, &ConsoleReaderModule),
    row(
        "System.IO.StreamReader",
        TypeKind::Class,
        "System.IO.TextReader",
        STREAM,
        &ReaderModule,
    ),
    row(
        "System.IO.StringReader",
        TypeKind::Class,
        "System.IO.TextReader",
        STREAM,
        &ReaderModule,
    ),
    class_with("System.IO.TextWriter", STREAM, &WriterModule),
    row(
        "System.IO.StreamWriter",
        TypeKind::Class,
        "System.IO.TextWriter",
        STREAM,
        &WriterModule,
    ),
    row(
        "System.IO.StringWriter",
        TypeKind::Class,
        "System.IO.TextWriter",
        STREAM,
        &WriterModule,
    ),
    class_with("System.IO.BinaryReader", STREAM, &BinaryReaderModule),
    class_with("System.IO.BinaryWriter", STREAM, &BinaryWriterModule),
    class_with("System.Collections.ArrayList", LIST, &CollectionModule),
    class_with(
        "System.Collections.Hashtable",
        DICT,
        &HashtableModule { ordered: false },
    ),
    class_with(
        "System.Collections.Specialized.OrderedDictionary",
        DICT,
        &HashtableModule { ordered: true },
    ),
    class_with("System.Collections.Queue", LIST, &CollectionModule),
    class_with("System.Collections.Stack", LIST, &CollectionModule),
    class_with("System.Collections.SortedList", DICT, &CollectionModule),
    value_type("System.Collections.DictionaryEntry", &[], &PairModule),
    class_with("System.Collections.Generic.List`1", LIST, &CollectionModule),
    class_with(
        "System.Collections.Generic.Dictionary`2",
        DICT,
        &CollectionModule,
    ),
    class_with(
        "System.Collections.Generic.SortedDictionary`2",
        DICT,
        &CollectionModule,
    ),
    class_with(
        "System.Collections.Generic.SortedList`2",
        DICT,
        &CollectionModule,
    ),
    class_with(
        "System.Collections.Generic.HashSet`1",
        LIST,
        &CollectionModule,
    ),
    class_with(
        "System.Collections.Generic.Queue`1",
        LIST,
        &CollectionModule,
    ),
    class_with(
        "System.Collections.Generic.Stack`1",
        LIST,
        &CollectionModule,
    ),
    class_with(
        "System.Collections.Generic.LinkedList`1",
        LIST,
        &CollectionModule,
    ),
    class("System.Collections.Generic.LinkedListNode`1", &NodeModule),
    value_type(
        "System.Collections.Generic.KeyValuePair`2",
        &[],
        &PairModule,
    ),
    class_with(
        "System.Collections.ObjectModel.Collection`1",
        LIST,
        &CollectionModule,
    ),
    class("System.Linq.Enumerable", &EnumerableModule),
    class(
        "System.Management.Automation.PSCredential",
        &CredentialModule,
    ),
    class("System.Net.NetworkCredential", &NetworkCredentialModule),
    class_with("System.Security.SecureString", STREAM, &SecureStringModule),
    class(
        "System.Management.Automation.WildcardPattern",
        &WildcardModule,
    ),
    class(
        "System.Management.Automation.Language.Parser",
        &ParserModule,
    ),
    class(
        "System.Management.Automation.Language.ScriptBlockAst",
        &AstModule,
    ),
    interface("System.IDisposable", &DefaultModule),
    interface("System.IComparable", &DefaultModule),
    interface("System.IConvertible", &DefaultModule),
    interface("System.IFormattable", &DefaultModule),
    interface("System.IFormatProvider", &DefaultModule),
    interface("System.Collections.IEnumerator", &DefaultModule),
    interface(
        "System.Collections.IEnumerable",
        &EnumerableInterface { dictionary: false },
    ),
    interface(
        "System.Collections.ICollection",
        &EnumerableInterface { dictionary: false },
    ),
    interface(
        "System.Collections.IList",
        &EnumerableInterface { dictionary: false },
    ),
    interface(
        "System.Collections.IDictionary",
        &EnumerableInterface { dictionary: true },
    ),
    interface(
        "System.Collections.Generic.IEnumerable`1",
        &EnumerableInterface { dictionary: false },
    ),
    interface(
        "System.Collections.Generic.ICollection`1",
        &EnumerableInterface { dictionary: false },
    ),
    interface(
        "System.Collections.Generic.IList`1",
        &EnumerableInterface { dictionary: false },
    ),
    interface(
        "System.Collections.Generic.IDictionary`2",
        &EnumerableInterface { dictionary: true },
    ),
    class("System.Action", &DelegateModule),
    class("System.Action`1", &DelegateModule),
    class("System.Action`2", &DelegateModule),
    class("System.Action`3", &DelegateModule),
    class("System.Action`4", &DelegateModule),
    class("System.Func`1", &DelegateModule),
    class("System.Func`2", &DelegateModule),
    class("System.Func`3", &DelegateModule),
    class("System.Func`4", &DelegateModule),
    class("System.Func`5", &DelegateModule),
    class("System.Predicate`1", &DelegateModule),
    class("System.Comparison`1", &DelegateModule),
    class("System.Converter`2", &DelegateModule),
    class(
        "System.Text.RegularExpressions.MatchEvaluator",
        &DelegateModule,
    ),
    enumeration(
        "System.StringComparison",
        &EnumModule {
            values: e::STRING_COMPARISON,
            flags: false,
        },
    ),
    enumeration(
        "System.MidpointRounding",
        &EnumModule {
            values: e::MIDPOINT_ROUNDING,
            flags: false,
        },
    ),
    enumeration(
        "System.DayOfWeek",
        &EnumModule {
            values: e::DAY_OF_WEEK,
            flags: false,
        },
    ),
    enumeration(
        "System.DateTimeKind",
        &EnumModule {
            values: e::DATE_TIME_KIND,
            flags: false,
        },
    ),
    enumeration(
        "System.StringSplitOptions",
        &EnumModule {
            values: e::STRING_SPLIT_OPTIONS,
            flags: true,
        },
    ),
    enumeration(
        "System.ConsoleColor",
        &EnumModule {
            values: e::CONSOLE_COLOR,
            flags: false,
        },
    ),
    enumeration(
        "System.Environment+SpecialFolder",
        &EnumModule {
            values: e::SPECIAL_FOLDER,
            flags: false,
        },
    ),
    enumeration(
        "System.Environment+SpecialFolderOption",
        &EnumModule {
            values: e::SPECIAL_FOLDER_OPTION,
            flags: false,
        },
    ),
    enumeration(
        "System.EnvironmentVariableTarget",
        &EnumModule {
            values: e::ENV_TARGET,
            flags: false,
        },
    ),
    enumeration(
        "System.IO.FileMode",
        &EnumModule {
            values: e::FILE_MODE,
            flags: false,
        },
    ),
    enumeration(
        "System.IO.FileAccess",
        &EnumModule {
            values: e::FILE_ACCESS,
            flags: true,
        },
    ),
    enumeration(
        "System.IO.FileShare",
        &EnumModule {
            values: e::FILE_SHARE,
            flags: true,
        },
    ),
    enumeration(
        "System.IO.SearchOption",
        &EnumModule {
            values: e::SEARCH_OPTION,
            flags: false,
        },
    ),
    enumeration(
        "System.IO.SeekOrigin",
        &EnumModule {
            values: e::SEEK_ORIGIN,
            flags: false,
        },
    ),
    enumeration(
        "System.IO.FileAttributes",
        &EnumModule {
            values: e::FILE_ATTRIBUTES,
            flags: true,
        },
    ),
    enumeration(
        "System.IO.DriveType",
        &EnumModule {
            values: e::DRIVE_TYPE,
            flags: false,
        },
    ),
    enumeration(
        "System.Text.RegularExpressions.RegexOptions",
        &EnumModule {
            values: e::REGEX_OPTIONS,
            flags: true,
        },
    ),
    enumeration(
        "System.Text.NormalizationForm",
        &EnumModule {
            values: e::NORMALIZATION_FORM,
            flags: false,
        },
    ),
    enumeration(
        "System.Globalization.NumberStyles",
        &EnumModule {
            values: e::NUMBER_STYLES,
            flags: true,
        },
    ),
    enumeration(
        "System.Globalization.DateTimeStyles",
        &EnumModule {
            values: e::DATE_TIME_STYLES,
            flags: true,
        },
    ),
    enumeration(
        "System.UriKind",
        &EnumModule {
            values: e::URI_KIND,
            flags: false,
        },
    ),
    enumeration(
        "System.UriPartial",
        &EnumModule {
            values: e::URI_PARTIAL,
            flags: false,
        },
    ),
    enumeration(
        "System.Base64FormattingOptions",
        &EnumModule {
            values: e::BASE64_OPTIONS,
            flags: true,
        },
    ),
    enumeration(
        "System.GCCollectionMode",
        &EnumModule {
            values: e::GC_MODE,
            flags: false,
        },
    ),
    enumeration(
        "System.PlatformID",
        &EnumModule {
            values: e::PLATFORM_ID,
            flags: false,
        },
    ),
    enumeration(
        "System.Management.Automation.WildcardOptions",
        &EnumModule {
            values: e::WILDCARD_OPTIONS,
            flags: true,
        },
    ),
    class(
        "System.Security.Cryptography.HashAlgorithm",
        &HashBaseModule,
    ),
    hash_row(
        "System.Security.Cryptography.MD5",
        &HashModule(HashKind::Md5),
    ),
    hash_row(
        "System.Security.Cryptography.MD5CryptoServiceProvider",
        &HashModule(HashKind::Md5),
    ),
    hash_row(
        "System.Security.Cryptography.SHA1",
        &HashModule(HashKind::Sha1),
    ),
    hash_row(
        "System.Security.Cryptography.SHA1Managed",
        &HashModule(HashKind::Sha1),
    ),
    hash_row(
        "System.Security.Cryptography.SHA1CryptoServiceProvider",
        &HashModule(HashKind::Sha1),
    ),
    hash_row(
        "System.Security.Cryptography.SHA256",
        &HashModule(HashKind::Sha256),
    ),
    hash_row(
        "System.Security.Cryptography.SHA256Managed",
        &HashModule(HashKind::Sha256),
    ),
    hash_row(
        "System.Security.Cryptography.SHA256CryptoServiceProvider",
        &HashModule(HashKind::Sha256),
    ),
    hash_row(
        "System.Security.Cryptography.SHA384",
        &HashModule(HashKind::Sha384),
    ),
    hash_row(
        "System.Security.Cryptography.SHA384Managed",
        &HashModule(HashKind::Sha384),
    ),
    hash_row(
        "System.Security.Cryptography.SHA384CryptoServiceProvider",
        &HashModule(HashKind::Sha384),
    ),
    hash_row(
        "System.Security.Cryptography.SHA512",
        &HashModule(HashKind::Sha512),
    ),
    hash_row(
        "System.Security.Cryptography.SHA512Managed",
        &HashModule(HashKind::Sha512),
    ),
    hash_row(
        "System.Security.Cryptography.SHA512CryptoServiceProvider",
        &HashModule(HashKind::Sha512),
    ),
    hash_row(
        "System.Security.Cryptography.HMACMD5",
        &HmacModule(HashKind::Md5),
    ),
    hash_row(
        "System.Security.Cryptography.HMACSHA1",
        &HmacModule(HashKind::Sha1),
    ),
    hash_row(
        "System.Security.Cryptography.HMACSHA256",
        &HmacModule(HashKind::Sha256),
    ),
    hash_row(
        "System.Security.Cryptography.HMACSHA384",
        &HmacModule(HashKind::Sha384),
    ),
    hash_row(
        "System.Security.Cryptography.HMACSHA512",
        &HmacModule(HashKind::Sha512),
    ),
    class(
        "System.Security.Cryptography.HashAlgorithmName",
        &HashNameModule,
    ),
    class_with(
        "System.Security.Cryptography.RandomNumberGenerator",
        STREAM,
        &CryptoRandomModule,
    ),
    row(
        "System.Security.Cryptography.RNGCryptoServiceProvider",
        TypeKind::Class,
        "System.Security.Cryptography.RandomNumberGenerator",
        STREAM,
        &CryptoRandomModule,
    ),
    class_with(
        "System.Security.Cryptography.Rfc2898DeriveBytes",
        STREAM,
        &DeriveModule,
    ),
    class_with("System.Security.Cryptography.Aes", STREAM, &AesModule),
    row(
        "System.Security.Cryptography.AesManaged",
        TypeKind::Class,
        "System.Security.Cryptography.Aes",
        STREAM,
        &AesModule,
    ),
    row(
        "System.Security.Cryptography.AesCryptoServiceProvider",
        TypeKind::Class,
        "System.Security.Cryptography.Aes",
        STREAM,
        &AesModule,
    ),
    class_with("System.Security.Cryptography.AesGcm", STREAM, &GcmModule),
    interface(
        "System.Security.Cryptography.ICryptoTransform",
        &DefaultModule,
    ),
    class_with(
        "System.Security.Cryptography.CryptoTransform",
        TRANSFORM,
        &TransformModule,
    ),
    class_with(
        "System.Security.Cryptography.X509Certificates.X509Certificate2",
        STREAM,
        &CertificateModule,
    ),
    enumeration(
        "System.Security.Cryptography.CipherMode",
        &EnumModule {
            values: e::CIPHER_MODE,
            flags: false,
        },
    ),
    enumeration(
        "System.Security.Cryptography.PaddingMode",
        &EnumModule {
            values: e::PADDING_MODE,
            flags: false,
        },
    ),
    class(XML_BASE, &XmlModule),
    xml_row("System.Xml.XmlDocument"),
    xml_row("System.Xml.XmlElement"),
    xml_row("System.Xml.XmlAttribute"),
    xml_row("System.Xml.XmlText"),
    xml_row("System.Xml.XmlCDataSection"),
    xml_row("System.Xml.XmlComment"),
    xml_row("System.Xml.XmlDeclaration"),
    xml_row("System.Xml.XmlProcessingInstruction"),
    class_with("System.Xml.XmlNodeList", LIST, &XmlModule),
    class_with("System.Xml.XmlAttributeCollection", LIST, &XmlModule),
    enumeration(
        "System.Xml.XmlNodeType",
        &EnumModule {
            values: e::NODE_TYPE,
            flags: false,
        },
    ),
    class("System.Net.IPAddress", &IpModule),
    class("System.Net.IPHostEntry", &HostEntryModule),
    class("System.Net.Dns", &DnsModule),
    class("System.Net.WebUtility", &UtilityModule { upper: true }),
    class("System.Web.HttpUtility", &UtilityModule { upper: false }),
    class("System.Net.ServicePointManager", &ServicePointModule),
    class_with("System.Net.WebClient", STREAM, &WebClientModule),
    class("System.Net.WebHeaderCollection", &HeadersModule),
    class_with("System.Net.Sockets.TcpClient", STREAM, &TcpModule),
    row(
        "System.Net.Sockets.NetworkStream",
        TypeKind::Class,
        "System.IO.Stream",
        STREAM,
        &NetworkStreamModule,
    ),
    class_with("System.Net.NetworkInformation.Ping", STREAM, &PingModule),
    class("System.Net.NetworkInformation.PingReply", &ReplyModule),
    class_with("System.Net.Http.HttpClient", STREAM, &ClientModule),
    class_with("System.Net.Http.HttpClientHandler", STREAM, &HandlerModule),
    class_with(
        "System.Net.Http.HttpRequestMessage",
        STREAM,
        &RequestMessageModule,
    ),
    class_with(
        "System.Net.Http.HttpResponseMessage",
        STREAM,
        &ResponseMessageModule,
    ),
    class_with("System.Net.Http.HttpContent", STREAM, &ContentModule),
    http_row("System.Net.Http.StringContent", &ContentModule),
    http_row("System.Net.Http.ByteArrayContent", &ContentModule),
    http_row("System.Net.Http.FormUrlEncodedContent", &ContentModule),
    class("System.Net.Http.HttpMethod", &MethodModule),
    class("System.Net.Http.Headers.HttpHeaders", &HeadersModule),
    class(
        "System.Net.Http.Headers.AuthenticationHeaderValue",
        &AuthenticationModule,
    ),
    enumeration(
        "System.Net.HttpStatusCode",
        &EnumModule {
            values: e::HTTP_STATUS,
            flags: false,
        },
    ),
    enumeration(
        "System.Net.SecurityProtocolType",
        &EnumModule {
            values: e::SECURITY_PROTOCOL,
            flags: true,
        },
    ),
    enumeration(
        "System.Net.Sockets.AddressFamily",
        &EnumModule {
            values: e::ADDRESS_FAMILY,
            flags: false,
        },
    ),
    enumeration(
        "System.Net.NetworkInformation.IPStatus",
        &EnumModule {
            values: e::IP_STATUS,
            flags: false,
        },
    ),
    class("System.Threading.Tasks.Task", &TaskModule),
    class("System.Runtime.CompilerServices.TaskAwaiter", &TaskModule),
    class("System.Threading.Thread", &ThreadModule),
    class("System.Threading.Interlocked", &InterlockedModule),
    class("System.Diagnostics.Stopwatch", &StopwatchModule),
    class_with("System.Diagnostics.Process", STREAM, &ProcessModule),
    class("System.Diagnostics.ProcessStartInfo", &StartInfoModule),
    class("System.Diagnostics.ProcessInputWriter", &InputWriterModule),
    enumeration(
        "System.Diagnostics.ProcessWindowStyle",
        &EnumModule {
            values: e::WINDOW_STYLE,
            flags: false,
        },
    ),
];

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
