// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::types
// Responsibility:   .NET types visible to scripts and the providers that supply them.
// Dependencies:     indexmap, parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! .NET types visible to scripts and the providers that supply them.
//!
//! Danaco Nurt runs PowerShell scripts without .NET. Every type a script can
//! name (`[System.IO.File]`, `[int]`, `[System.Collections.Generic.List[string]]`)
//! is an implementation of [`PsType`] supplied by a [`TypeProvider`]:
//!
//! - the runtime supplies the language types (primitives, `string`, arrays,
//!   `hashtable`, `pscustomobject`, `scriptblock`, `ErrorRecord`) and the
//!   script classes and enums it defines;
//! - `nurt-ps-bcl` supplies the emulated base class library;
//! - `nurt-ps-cmdlets` supplies the COM classes on Windows through
//!   [`TypeProvider::resolve_prog_id`];
//! - a later bridge to a real .NET runtime (`hostfxr`) is one more provider
//!   added at the end of the list, so emulated types keep priority.
//!
//! A name that no provider resolves is reported with `E_DOTNET_UNAVAILABLE`.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use indexmap::IndexMap;
use parking_lot::RwLock;

use crate::context::CallContext;
use crate::error::RuntimeError;
use crate::value::{Value, fold_case};

/// A shared type.
pub type TypeRef = Arc<dyn PsType>;

/// Kind of a .NET type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TypeKind {
    /// A reference type.
    Class,
    /// A value type (`struct`): numbers, `DateTime`, `Guid`.
    ValueType,
    /// An enum.
    Enum,
    /// An interface.
    Interface,
    /// An array type.
    Array,
}

/// Kind of a member reported by `Get-Member`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MemberKind {
    /// `Property`.
    Property,
    /// `Method`.
    Method,
    /// `Field` (shown by PowerShell as `Property` for static fields).
    Field,
    /// `Event`.
    Event,
    /// `ParameterizedProperty` (an indexer, `Item`).
    ParameterizedProperty,
}

impl MemberKind {
    /// Name as `Get-Member` prints it in `MemberType`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            MemberKind::Property | MemberKind::Field => "Property",
            MemberKind::Method => "Method",
            MemberKind::Event => "Event",
            MemberKind::ParameterizedProperty => "ParameterizedProperty",
        }
    }
}

/// Description of a member for `Get-Member` and tab completion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberInfo {
    /// Member name.
    pub name: String,
    /// Kind.
    pub kind: MemberKind,
    /// Text of the `Definition` column, for example
    /// `string Substring(int startIndex), string Substring(int startIndex, int length)`
    /// or `int Length {get;}`.
    pub definition: String,
    /// Whether the member is static.
    pub is_static: bool,
}

impl MemberInfo {
    /// A property with its definition text.
    #[must_use]
    pub fn property(name: &str, definition: &str) -> Self {
        MemberInfo {
            name: name.to_owned(),
            kind: MemberKind::Property,
            definition: definition.to_owned(),
            is_static: false,
        }
    }

    /// A method with its definition text.
    #[must_use]
    pub fn method(name: &str, definition: &str) -> Self {
        MemberInfo {
            name: name.to_owned(),
            kind: MemberKind::Method,
            definition: definition.to_owned(),
            is_static: false,
        }
    }

    /// The same member marked static.
    #[must_use]
    pub fn into_static(mut self) -> Self {
        self.is_static = true;
        self
    }
}

/// A .NET type known to the interpreter.
///
/// Static members are used through `[T]::Member`, constructors through
/// `[T]::new(…)`, `New-Object T` and casts with a constructor argument.
/// Member names are compared without regard to case.
pub trait PsType: Send + Sync + fmt::Debug {
    /// Full name with namespace, for example `System.IO.File`; for a generic
    /// type with arguments, the PowerShell form
    /// `System.Collections.Generic.List[string]`.
    fn full_name(&self) -> &str;

    /// Kind of the type.
    fn kind(&self) -> TypeKind;

    /// Base class; `None` for `System.Object` and interfaces.
    fn base_type(&self) -> Option<TypeRef>;

    /// Full names of the implemented interfaces, for `-is` and typed
    /// `catch`.
    fn interfaces(&self) -> Vec<String> {
        Vec::new()
    }

    /// Generic type arguments.
    fn generic_arguments(&self) -> Vec<TypeRef> {
        Vec::new()
    }

    /// Element type of an array type.
    fn element_type(&self) -> Option<TypeRef> {
        None
    }

    /// Whether `value` is an instance of this type (`-is`). The default
    /// compares the type name of the value, and of its base types when the
    /// value is an emulated instance, with [`Self::full_name`].
    fn is_instance(&self, value: &Value) -> bool {
        let target = fold_case(self.full_name());
        let mut current = match value {
            Value::Instance(instance) => Some(instance.ps_type()),
            other => {
                return other
                    .type_name()
                    .is_some_and(|name| fold_case(&name) == target);
            }
        };
        while let Some(ty) = current {
            if fold_case(ty.full_name()) == target
                || ty
                    .interfaces()
                    .iter()
                    .any(|interface| fold_case(interface) == target)
            {
                return true;
            }
            current = ty.base_type();
        }
        false
    }

    /// Conversion specific to this type, tried by the runtime before its
    /// general rules: parsing text (`[version]'1.2'`, `[guid]'…'`,
    /// `[ipaddress]'192.0.2.1'`), a constructor with one argument, a
    /// conversion from a hashtable to properties. `Ok(None)` leaves the
    /// conversion to the general rules.
    ///
    /// # Errors
    ///
    /// `PSInvalidCastException` when the value has the right shape but an
    /// invalid content.
    fn convert_from(
        &self,
        value: &Value,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let _ = (value, cx);
        Ok(None)
    }

    /// Creates an instance: `[T]::new(args)`, `New-Object T -ArgumentList`.
    ///
    /// # Errors
    ///
    /// `MethodException` when no constructor takes `args`; the default
    /// reports that the type has no constructor.
    fn construct(&self, args: &[Value], cx: &mut dyn CallContext) -> Result<Value, RuntimeError> {
        let _ = (args, cx);
        Err(RuntimeError::new(
            "System.Management.Automation.MethodException",
            format!(
                "A constructor was not found. Cannot find an appropriate constructor for type {}.",
                self.full_name()
            ),
        )
        .with_id("CannotFindAppropriateCtor"))
    }

    /// Value of a static property or field; `Ok(None)` when there is none.
    ///
    /// # Errors
    ///
    /// The exception of the getter.
    fn get_static(
        &self,
        name: &str,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let _ = (name, cx);
        Ok(None)
    }

    /// Sets a static property or field; `Ok(false)` when there is none.
    ///
    /// # Errors
    ///
    /// The exception of the setter or a read-only member.
    fn set_static(
        &self,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let _ = (name, value, cx);
        Ok(false)
    }

    /// Calls a static method; `Ok(None)` when there is none,
    /// `Ok(Some(Value::AutomationNull))` for a `void` method.
    ///
    /// # Errors
    ///
    /// `MethodException` for arguments that match no overload, or the
    /// exception of the method.
    fn invoke_static(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let _ = (name, args, cx);
        Ok(None)
    }

    /// Value of the instance property `name` of `target`, a value of this
    /// type that is not a [`Value::Instance`] (a string, a number, a date,
    /// an array, a hashtable); `Ok(None)` when there is no such property.
    /// Objects of emulated types answer through
    /// [`crate::instance::NetInstance`] instead.
    ///
    /// # Errors
    ///
    /// The exception of the getter.
    fn get_instance_property(
        &self,
        target: &Value,
        name: &str,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let _ = (target, name, cx);
        Ok(None)
    }

    /// Sets the instance property `name` of `target` as in
    /// [`Self::get_instance_property`]; `Ok(false)` when there is no such
    /// property.
    ///
    /// # Errors
    ///
    /// The exception of the setter or a read-only property.
    fn set_instance_property(
        &self,
        target: &Value,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let _ = (target, name, value, cx);
        Ok(false)
    }

    /// Calls the instance method `name` on `target` as in
    /// [`Self::get_instance_property`]: `"abc".Substring(1)`,
    /// `(Get-Date).AddDays(1)`, `$hash.ContainsKey('a')`. `Ok(None)` when
    /// there is no such method, `Ok(Some(Value::AutomationNull))` for a
    /// `void` method.
    ///
    /// # Errors
    ///
    /// `MethodException` for arguments that match no overload, or the
    /// exception of the method.
    fn invoke_instance_method(
        &self,
        target: &Value,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let _ = (target, name, args, cx);
        Ok(None)
    }

    /// Static members for `Get-Member -Static`.
    fn static_members(&self) -> Vec<MemberInfo> {
        Vec::new()
    }

    /// Instance members for `Get-Member`.
    fn instance_members(&self) -> Vec<MemberInfo> {
        Vec::new()
    }

    /// Names and numbers of the values of an enum type, in declaration
    /// order; `None` for other kinds.
    fn enum_values(&self) -> Option<Vec<(String, i128)>> {
        None
    }

    /// Whether an enum type has the `[Flags()]` attribute.
    fn is_flags(&self) -> bool {
        false
    }
}

/// A source of types.
pub trait TypeProvider: Send + Sync {
    /// Name of the provider for diagnostics, for example `nurt-ps-bcl`.
    fn name(&self) -> &str;

    /// The type with the full name `full_name`, compared without regard to
    /// case. A generic type definition is named with its arity in the .NET
    /// form (`System.Collections.Generic.List`1`) and receives its
    /// arguments, already resolved; a non-generic type receives no
    /// arguments. `None` when the provider does not know the type.
    fn resolve(&self, full_name: &str, arguments: &[TypeRef]) -> Option<TypeRef>;

    /// Full names of the types of the provider, for completion and for the
    /// usage statistics of the test corpus.
    fn type_names(&self) -> Vec<String>;

    /// The COM class registered under `prog_id` (`WScript.Shell`), for
    /// `New-Object -ComObject` and `[type]::GetTypeFromProgID`; `None` when
    /// the provider has no COM classes or not this one.
    fn resolve_prog_id(&self, prog_id: &str) -> Option<TypeRef> {
        let _ = prog_id;
        None
    }
}

/// Type accelerators of PowerShell 7.5: short names usable in `[…]` and
/// their full type names.
pub const DEFAULT_ACCELERATORS: &[(&str, &str)] = &[
    ("Alias", "System.Management.Automation.AliasAttribute"),
    (
        "AllowEmptyCollection",
        "System.Management.Automation.AllowEmptyCollectionAttribute",
    ),
    (
        "AllowEmptyString",
        "System.Management.Automation.AllowEmptyStringAttribute",
    ),
    (
        "AllowNull",
        "System.Management.Automation.AllowNullAttribute",
    ),
    (
        "ArgumentCompleter",
        "System.Management.Automation.ArgumentCompleterAttribute",
    ),
    (
        "ArgumentCompletions",
        "System.Management.Automation.ArgumentCompletionsAttribute",
    ),
    ("array", "System.Array"),
    ("bigint", "System.Numerics.BigInteger"),
    ("bool", "System.Boolean"),
    ("byte", "System.Byte"),
    ("char", "System.Char"),
    (
        "CmdletBinding",
        "System.Management.Automation.CmdletBindingAttribute",
    ),
    ("cultureinfo", "System.Globalization.CultureInfo"),
    ("datetime", "System.DateTime"),
    ("decimal", "System.Decimal"),
    ("double", "System.Double"),
    ("float", "System.Single"),
    ("guid", "System.Guid"),
    ("hashtable", "System.Collections.Hashtable"),
    ("int", "System.Int32"),
    ("int16", "System.Int16"),
    ("int32", "System.Int32"),
    ("int64", "System.Int64"),
    ("ipaddress", "System.Net.IPAddress"),
    ("IPEndpoint", "System.Net.IPEndPoint"),
    ("long", "System.Int64"),
    ("mailaddress", "System.Net.Mail.MailAddress"),
    (
        "NullString",
        "System.Management.Automation.Language.NullString",
    ),
    ("object", "System.Object"),
    (
        "ordered",
        "System.Collections.Specialized.OrderedDictionary",
    ),
    (
        "OutputType",
        "System.Management.Automation.OutputTypeAttribute",
    ),
    (
        "Parameter",
        "System.Management.Automation.ParameterAttribute",
    ),
    (
        "PhysicalAddress",
        "System.Net.NetworkInformation.PhysicalAddress",
    ),
    ("powershell", "System.Management.Automation.PowerShell"),
    ("pscredential", "System.Management.Automation.PSCredential"),
    ("pscustomobject", "System.Management.Automation.PSObject"),
    (
        "PSDefaultValue",
        "System.Management.Automation.PSDefaultValueAttribute",
    ),
    ("psmoduleinfo", "System.Management.Automation.PSModuleInfo"),
    ("psobject", "System.Management.Automation.PSObject"),
    ("psvariable", "System.Management.Automation.PSVariable"),
    (
        "PSTypeName",
        "System.Management.Automation.PSTypeNameAttribute",
    ),
    ("ref", "System.Management.Automation.PSReference"),
    ("regex", "System.Text.RegularExpressions.Regex"),
    (
        "runspacefactory",
        "System.Management.Automation.Runspaces.RunspaceFactory",
    ),
    ("sbyte", "System.SByte"),
    ("scriptblock", "System.Management.Automation.ScriptBlock"),
    ("securestring", "System.Security.SecureString"),
    ("semver", "System.Management.Automation.SemanticVersion"),
    ("short", "System.Int16"),
    ("single", "System.Single"),
    ("string", "System.String"),
    (
        "SupportsWildcards",
        "System.Management.Automation.SupportsWildcardsAttribute",
    ),
    ("switch", "System.Management.Automation.SwitchParameter"),
    ("timespan", "System.TimeSpan"),
    ("type", "System.Type"),
    ("uint", "System.UInt32"),
    ("uint16", "System.UInt16"),
    ("uint32", "System.UInt32"),
    ("uint64", "System.UInt64"),
    ("ulong", "System.UInt64"),
    ("uri", "System.Uri"),
    ("ushort", "System.UInt16"),
    (
        "ValidateCount",
        "System.Management.Automation.ValidateCountAttribute",
    ),
    (
        "ValidateDrive",
        "System.Management.Automation.ValidateDriveAttribute",
    ),
    (
        "ValidateLength",
        "System.Management.Automation.ValidateLengthAttribute",
    ),
    (
        "ValidateNotNull",
        "System.Management.Automation.ValidateNotNullAttribute",
    ),
    (
        "ValidateNotNullOrEmpty",
        "System.Management.Automation.ValidateNotNullOrEmptyAttribute",
    ),
    (
        "ValidateNotNullOrWhiteSpace",
        "System.Management.Automation.ValidateNotNullOrWhiteSpaceAttribute",
    ),
    (
        "ValidatePattern",
        "System.Management.Automation.ValidatePatternAttribute",
    ),
    (
        "ValidateRange",
        "System.Management.Automation.ValidateRangeAttribute",
    ),
    (
        "ValidateScript",
        "System.Management.Automation.ValidateScriptAttribute",
    ),
    (
        "ValidateSet",
        "System.Management.Automation.ValidateSetAttribute",
    ),
    (
        "ValidateTrustedData",
        "System.Management.Automation.ValidateTrustedDataAttribute",
    ),
    (
        "ValidateUserDrive",
        "System.Management.Automation.ValidateUserDriveAttribute",
    ),
    ("version", "System.Version"),
    ("void", "System.Void"),
    (
        "WildcardPattern",
        "System.Management.Automation.WildcardPattern",
    ),
    (
        "X500DistinguishedName",
        "System.Security.Cryptography.X509Certificates.X500DistinguishedName",
    ),
    (
        "X509Certificate",
        "System.Security.Cryptography.X509Certificates.X509Certificate",
    ),
    ("xml", "System.Xml.XmlDocument"),
];

/// The types known to a session: providers, accelerators and the types the
/// session defines (script classes and enums).
pub struct TypeRegistry {
    providers: RwLock<Vec<Arc<dyn TypeProvider>>>,
    accelerators: RwLock<IndexMap<String, String>>,
    defined: RwLock<IndexMap<String, TypeRef>>,
    cache: RwLock<HashMap<String, TypeRef>>,
}

impl fmt::Debug for TypeRegistry {
    /// Writes the debug form of the registry to the formatter.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let providers: Vec<String> = self
            .providers
            .read()
            .iter()
            .map(|provider| provider.name().to_owned())
            .collect();
        f.debug_struct("TypeRegistry")
            .field("providers", &providers)
            .field("accelerators", &self.accelerators.read().len())
            .field("defined", &self.defined.read().len())
            .finish_non_exhaustive()
    }
}

impl Default for TypeRegistry {
    /// Returns the empty registry of types.
    fn default() -> Self {
        TypeRegistry::new()
    }
}

impl TypeRegistry {
    /// A registry without providers and with the accelerators of
    /// [`DEFAULT_ACCELERATORS`].
    #[must_use]
    pub fn new() -> Self {
        let accelerators = DEFAULT_ACCELERATORS
            .iter()
            .map(|(name, full)| (fold_case(name), (*full).to_owned()))
            .collect();
        TypeRegistry {
            providers: RwLock::new(Vec::new()),
            accelerators: RwLock::new(accelerators),
            defined: RwLock::new(IndexMap::new()),
            cache: RwLock::new(HashMap::new()),
        }
    }

    /// Adds a provider after the existing ones; earlier providers win.
    pub fn add_provider(&self, provider: Arc<dyn TypeProvider>) {
        self.providers.write().push(provider);
        self.cache.write().clear();
    }

    /// Adds or replaces an accelerator
    /// (`[psobject].Assembly.GetType('System.Management.Automation.TypeAccelerators')::Add`).
    pub fn add_accelerator(&self, name: &str, full_name: &str) {
        self.accelerators
            .write()
            .insert(fold_case(name), full_name.to_owned());
        self.cache.write().clear();
    }

    /// Accelerators as written names in lower case and full type names.
    #[must_use]
    pub fn accelerators(&self) -> Vec<(String, String)> {
        self.accelerators
            .read()
            .iter()
            .map(|(name, full)| (name.to_lowercase(), full.clone()))
            .collect()
    }

    /// Defines a type of the session (a script class or enum), replacing a
    /// previous definition of the same name.
    pub fn define(&self, ty: TypeRef) {
        let key = fold_case(ty.full_name());
        self.defined.write().insert(key, ty);
        self.cache.write().clear();
    }

    /// Resolves the type named `name` as a type literal does: a defined
    /// type, an accelerator, the exact full name, the name prefixed with
    /// `System.`, then the name prefixed with each namespace of `using
    /// namespace` in `namespaces`. `arguments` are the resolved arguments of
    /// a generic type; `name` is then the definition name without arity
    /// (`System.Collections.Generic.List`), to which the registry appends
    /// the arity. Array types are built by the runtime from the element
    /// type and are not resolved here.
    #[must_use]
    pub fn resolve(
        &self,
        name: &str,
        arguments: &[TypeRef],
        namespaces: &[String],
    ) -> Option<TypeRef> {
        let cache_key = cache_key(name, arguments, namespaces);
        if let Some(found) = self.cache.read().get(&cache_key) {
            return Some(found.clone());
        }
        let found = self.lookup(name, arguments, namespaces)?;
        self.cache.write().insert(cache_key, found.clone());
        Some(found)
    }

    /// The COM class registered under `prog_id`, asked of each provider in
    /// order.
    #[must_use]
    pub fn resolve_prog_id(&self, prog_id: &str) -> Option<TypeRef> {
        self.providers
            .read()
            .iter()
            .find_map(|provider| provider.resolve_prog_id(prog_id))
    }

    /// Full names of the defined types and of the types of every provider.
    #[must_use]
    pub fn type_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .defined
            .read()
            .values()
            .map(|ty| ty.full_name().to_owned())
            .collect();
        for provider in self.providers.read().iter() {
            names.extend(provider.type_names());
        }
        names
    }

    /// Looks up the type by the name, the arguments and the namespaces.
    fn lookup(&self, name: &str, arguments: &[TypeRef], namespaces: &[String]) -> Option<TypeRef> {
        if arguments.is_empty()
            && let Some(found) = self.defined.read().get(&fold_case(name))
        {
            return Some(found.clone());
        }
        let accelerated = self.accelerators.read().get(&fold_case(name)).cloned();
        let mut candidates: Vec<String> = Vec::new();
        if let Some(full) = accelerated {
            candidates.push(full);
        }
        candidates.push(name.to_owned());
        candidates.push(format!("System.{name}"));
        candidates.extend(
            namespaces
                .iter()
                .map(|namespace| format!("{namespace}.{name}")),
        );
        let providers = self.providers.read();
        candidates.iter().find_map(|candidate| {
            // A name that already carries its arity (`List`1`) is used as is.
            let full = if arguments.is_empty() || candidate.contains('`') {
                candidate.clone()
            } else {
                format!("{candidate}`{}", arguments.len())
            };
            providers
                .iter()
                .find_map(|provider| provider.resolve(&full, arguments))
        })
    }
}

/// Builds the cache key of the lookup.
fn cache_key(name: &str, arguments: &[TypeRef], namespaces: &[String]) -> String {
    let mut key = fold_case(name);
    for argument in arguments {
        key.push('|');
        key.push_str(&fold_case(argument.full_name()));
    }
    for namespace in namespaces {
        key.push(';');
        key.push_str(&fold_case(namespace));
    }
    key
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{PsType, TypeKind, TypeProvider, TypeRef, TypeRegistry};
    use crate::value::Value;

    #[derive(Debug)]
    struct Named(&'static str);

    impl PsType for Named {
        /// Returns the full name of the test type.
        fn full_name(&self) -> &str {
            self.0
        }
        /// Returns the kind of the test type.
        fn kind(&self) -> TypeKind {
            TypeKind::Class
        }
        /// Returns none because the test type has no base type.
        fn base_type(&self) -> Option<TypeRef> {
            None
        }
    }

    struct Fixed;

    impl TypeProvider for Fixed {
        /// Returns the name of the test provider.
        fn name(&self) -> &str {
            "fixed"
        }
        /// Resolves the type with the full name.
        fn resolve(&self, full_name: &str, arguments: &[TypeRef]) -> Option<TypeRef> {
            match (full_name.to_ascii_lowercase().as_str(), arguments.len()) {
                ("system.int32", 0) => Some(Arc::new(Named("System.Int32"))),
                ("system.io.file", 0) => Some(Arc::new(Named("System.IO.File"))),
                ("system.collections.generic.list`1", 1) => {
                    Some(Arc::new(Named("System.Collections.Generic.List[string]")))
                }
                _ => None,
            }
        }
        /// Returns the names of the types of the test provider.
        fn type_names(&self) -> Vec<String> {
            vec!["System.Int32".to_owned(), "System.IO.File".to_owned()]
        }
    }

    /// Builds the registry with the test provider.
    fn registry() -> TypeRegistry {
        let registry = TypeRegistry::new();
        registry.add_provider(Arc::new(Fixed));
        registry
    }

    /// Covers the case: resolves accelerators and system prefix.
    #[test]
    fn resolves_accelerators_and_system_prefix() {
        let registry = registry();
        let int = registry
            .resolve("INT", &[], &[])
            .map(|ty| ty.full_name().to_owned());
        assert_eq!(int.as_deref(), Some("System.Int32"));
        let file = registry
            .resolve("IO.File", &[], &[])
            .map(|ty| ty.full_name().to_owned());
        assert_eq!(file.as_deref(), Some("System.IO.File"));
        assert!(registry.resolve("Missing.Type", &[], &[]).is_none());
    }

    /// Covers the case: resolves using namespace and generics.
    #[test]
    fn resolves_using_namespace_and_generics() {
        let registry = registry();
        let file = registry.resolve("File", &[], &["System.IO".to_owned()]);
        assert!(file.is_some());
        let string: TypeRef = Arc::new(Named("System.String"));
        let list = registry.resolve("System.Collections.Generic.List", &[string], &[]);
        assert!(list.is_some());
    }

    /// Covers the case: defined types win.
    #[test]
    fn defined_types_win() {
        let registry = registry();
        registry.define(Arc::new(Named("File")));
        let file = registry
            .resolve("file", &[], &[])
            .map(|ty| ty.full_name().to_owned());
        assert_eq!(file.as_deref(), Some("File"));
    }

    /// Covers the case: default is instance compares type names.
    #[test]
    fn default_is_instance_compares_type_names() {
        let int = Named("System.Int32");
        assert!(int.is_instance(&Value::Int32(1)));
        assert!(!int.is_instance(&Value::Int64(1)));
        assert!(!int.is_instance(&Value::Null));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
