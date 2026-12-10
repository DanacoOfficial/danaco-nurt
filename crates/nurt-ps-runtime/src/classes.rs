// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::classes
// Responsibility:   Script classes and enums defined with `class` and `enum`.
// Dependencies:     nurt_ps_syntax, indexmap, parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Classes and enums.
//!
//! A `class` statement defines a type of the session: [`ClassType`] holds
//! properties, methods and constructors, [`ClassInstance`] is an object of
//! it. Inheritance from another script class or from an exception type,
//! constructors with `: base(…)` and `: this(…)`, `static` and `hidden`
//! members and the interfaces `IComparable`, `IEquatable` and `IDisposable`
//! are supported. An `enum` becomes [`ScriptEnum`].

use std::any::Any;
use std::sync::Arc;

use indexmap::IndexMap;
use nurt_ps_syntax::ast::{
    AttributeAst, ConstructorCallKind, ExpressionAst, FunctionMemberAst, MemberAst, ParamBlockAst,
    ParameterAst, PropertyMemberAst, ScriptBlockAst, TypeConstraintAst, TypeDefinitionAst,
    TypeDefinitionKind, TypeName,
};
use parking_lot::RwLock;

use crate::binder::Validator;
use crate::context::CallContext;
use crate::convert::{Prim, int_of, prim_of};
use crate::error::{ErrorCategory, RuntimeError};
use crate::instance::NetInstance;
use crate::interp::{Discard, Flow, Frame, Interp, R, rt_err};
use crate::lang_types::exception_is_a;
use crate::types::{MemberInfo, PsType, TypeKind, TypeRef};
use crate::value::{ScriptBlockValue, SessionStateId, Value, fold_case};

/// A property of a class.
pub(crate) struct PropDef {
    name: String,
    ty: Option<TypeName>,
    initial: Option<ExpressionAst>,
    is_static: bool,
    hidden: bool,
    validators: Vec<AttributeAst>,
}

/// A method or a constructor of a class.
pub(crate) struct MethodDef {
    name: String,
    parameters: Vec<ParameterAst>,
    return_type: Option<TypeName>,
    block: Arc<ScriptBlockValue>,
    is_static: bool,
    hidden: bool,
    call: Option<(ConstructorCallKind, Vec<ExpressionAst>)>,
}

/// A type defined by a `class` statement.
pub(crate) struct ClassType {
    name: String,
    base: Option<TypeRef>,
    base_class: Option<Arc<ClassType>>,
    interfaces: Vec<String>,
    props: Vec<PropDef>,
    methods: Vec<Arc<MethodDef>>,
    ctors: Vec<Arc<MethodDef>>,
    statics: RwLock<IndexMap<String, Value>>,
    source: Arc<str>,
    file: Option<std::path::PathBuf>,
    state: SessionStateId,
}

impl std::fmt::Debug for ClassType {
    /// Writes the debug form of the class type to the formatter.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClassType")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// An object of a script class.
pub(crate) struct ClassInstance {
    ty: Arc<ClassType>,
    view: Arc<ClassType>,
    props: Arc<RwLock<IndexMap<String, (String, Value)>>>,
}

impl std::fmt::Debug for ClassInstance {
    /// Writes the debug form of the class instance to the formatter.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClassInstance")
            .field("type", &self.ty.name)
            .finish_non_exhaustive()
    }
}

/// A type defined by an `enum` statement.
#[derive(Debug)]
pub(crate) struct ScriptEnum {
    name: String,
    values: Vec<(String, i128)>,
    flags: bool,
}

impl PsType for ScriptEnum {
    /// Returns the full name of the enumeration.
    fn full_name(&self) -> &str {
        &self.name
    }

    /// Returns the kind of the type.
    fn kind(&self) -> TypeKind {
        TypeKind::Enum
    }

    /// Returns none because the enumeration has no base type.
    fn base_type(&self) -> Option<TypeRef> {
        None
    }

    /// Returns the names and values of the enumeration.
    fn enum_values(&self) -> Option<Vec<(String, i128)>> {
        Some(self.values.clone())
    }

    /// Returns whether the enumeration is a set of flags.
    fn is_flags(&self) -> bool {
        self.flags
    }

    /// Returns the members of the enumeration as static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        self.values
            .iter()
            .map(|(name, number)| {
                MemberInfo::property(name, &format!("static {} {name} = {number}", self.name))
                    .into_static()
            })
            .collect()
    }
}

/// Returns the text of the type name or the default object type.
fn type_name_text(name: &Option<TypeName>) -> String {
    name.as_ref()
        .map_or_else(|| "System.Object".to_owned(), TypeName::full_name)
}

/// Returns the class and its base classes.
fn class_chain(class: &Arc<ClassType>) -> Vec<Arc<ClassType>> {
    let mut chain = vec![class.clone()];
    let mut current = class.base_class.clone();
    while let Some(level) = current {
        current = level.base_class.clone();
        chain.push(level);
    }
    chain
}

/// Returns the methods of the class chain with the name.
fn class_methods(class: &Arc<ClassType>, name: &str, want_static: bool) -> Vec<Arc<MethodDef>> {
    let mut found = Vec::new();
    for level in class_chain(class) {
        for method in &level.methods {
            if method.name.eq_ignore_ascii_case(name) && method.is_static == want_static {
                let same_signature = found.iter().any(|existing: &Arc<MethodDef>| {
                    existing.parameters.len() == method.parameters.len()
                });
                if !same_signature {
                    found.push(method.clone());
                }
            }
        }
    }
    found
}

/// Returns whether the class derives from the class with the name.
fn class_derives(class: &Arc<ClassType>, name: &str) -> bool {
    class_chain(class).iter().any(|level| {
        level.name.eq_ignore_ascii_case(name)
            || level
                .interfaces
                .iter()
                .any(|i| i.eq_ignore_ascii_case(name))
            || level
                .base
                .as_ref()
                .is_some_and(|b| exception_is_a(b.full_name(), name))
    })
}

impl ClassType {
    /// Returns whether the class derives from an exception.
    fn is_exception(&self) -> bool {
        let mut current: Option<&ClassType> = Some(self);
        while let Some(class) = current {
            if let Some(base) = &class.base
                && exception_is_a(base.full_name(), "System.Exception")
                && class.base_class.is_none()
            {
                return true;
            }
            current = class.base_class.as_deref();
        }
        false
    }
}

/// Builds the error for the wrong number of arguments.
fn arity_error(name: &str, count: usize) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.MethodException",
        format!("Cannot find an overload for \"{name}\" and the argument count: \"{count}\"."),
    )
    .with_id("MethodCountCouldNotFindBest")
    .with_category(ErrorCategory::NotSpecified)
}

/// Returns the interpreter of the call context.
fn runtime_of(cx: &mut dyn CallContext) -> Result<&mut Interp, RuntimeError> {
    cx.runtime_any()
        .and_then(|any| any.downcast_mut::<Interp>())
        .ok_or_else(|| {
            RuntimeError::runtime("A script class can be used only inside the interpreter.")
        })
}

impl Interp {
    /// Returns the class that is defined for the type name.
    fn class_from_type(&self, name: &str) -> Option<Arc<ClassType>> {
        self.shared.classes.lock().get(&fold_case(name)).cloned()
    }

    /// Defines the class or enum of a `class` or `enum` statement.
    pub(crate) fn define_type_statement(&mut self, node: &TypeDefinitionAst) -> R<()> {
        match node.kind {
            TypeDefinitionKind::Enum => self.define_enum(node),
            TypeDefinitionKind::Class => self.define_class(node),
            TypeDefinitionKind::Interface => {
                Err(rt_err("Interfaces cannot be defined in scripts."))
            }
        }
    }

    /// Defines the enumeration of the node.
    fn define_enum(&mut self, node: &TypeDefinitionAst) -> R<()> {
        let mut values = Vec::new();
        let mut next: i128 = 0;
        let flags = node.attributes.iter().any(|a| {
            a.type_name
                .full_name()
                .to_ascii_lowercase()
                .starts_with("flags")
        });
        for member in &node.members {
            if let MemberAst::Property(property) = member {
                let number = match &property.initial_value {
                    Some(expression) => {
                        let value = self.eval_expr(expression)?;
                        int_of(&value).unwrap_or(next)
                    }
                    None => next,
                };
                values.push((property.name.clone(), number));
                next = number + 1;
            }
        }
        let ty: TypeRef = Arc::new(ScriptEnum {
            name: node.name.clone(),
            values,
            flags,
        });
        self.shared.types.define(ty);
        Ok(())
    }

    /// Builds the script block of the method.
    fn method_block(
        &self,
        member: &FunctionMemberAst,
        source: &Arc<str>,
        file: &Option<std::path::PathBuf>,
        state: SessionStateId,
    ) -> Arc<ScriptBlockValue> {
        let mut ast: ScriptBlockAst = (*member.body).clone();
        ast.param_block = Some(ParamBlockAst {
            span: member.span,
            attributes: Vec::new(),
            parameters: member.parameters.clone(),
        });
        Arc::new(ScriptBlockValue {
            ast: Arc::new(ast),
            source: source.clone(),
            file: file.clone(),
            session_state: Some(state),
            is_filter: false,
            captured: None,
        })
    }

    /// Defines the class of the node.
    fn define_class(&mut self, node: &TypeDefinitionAst) -> R<()> {
        let frame = self.frame();
        let source = frame.source.clone();
        let file = frame.file.clone();
        let state = frame.state;
        let mut base: Option<TypeRef> = None;
        let mut base_class: Option<Arc<ClassType>> = None;
        let mut interfaces = Vec::new();
        for (index, constraint) in node.base_types.iter().enumerate() {
            let name = constraint.type_name.full_name();
            if let Some(class) = self.class_from_type(&name) {
                base = self
                    .shared
                    .types
                    .resolve(&name, &[], &self.namespaces.clone());
                base_class = Some(class);
                continue;
            }
            let resolved = self.resolve_type(&constraint.type_name);
            match resolved {
                Ok(ty) => {
                    if ty.kind() == TypeKind::Interface || (index > 0 && name.starts_with('I')) {
                        interfaces.push(ty.full_name().to_owned());
                    } else {
                        base = Some(ty);
                    }
                }
                Err(_) => {
                    if name.starts_with('I') && name.len() > 1 {
                        interfaces.push(name);
                    } else {
                        return Err(Flow::from(
                            RuntimeError::runtime(format!("Unable to find type [{name}]."))
                                .with_id("TypeNotFound"),
                        ));
                    }
                }
            }
        }
        let mut props = Vec::new();
        let mut methods = Vec::new();
        let mut ctors = Vec::new();
        for member in &node.members {
            match member {
                MemberAst::Property(PropertyMemberAst {
                    name,
                    property_type,
                    attributes,
                    modifiers,
                    initial_value,
                    ..
                }) => props.push(PropDef {
                    name: name.clone(),
                    ty: property_type
                        .as_ref()
                        .map(|t: &TypeConstraintAst| t.type_name.clone()),
                    initial: initial_value.clone(),
                    is_static: modifiers.is_static,
                    hidden: modifiers.is_hidden,
                    validators: attributes.clone(),
                }),
                MemberAst::Function(function) => {
                    let block = self.method_block(function, &source, &file, state);
                    let def = Arc::new(MethodDef {
                        name: function.name.clone(),
                        parameters: function.parameters.clone(),
                        return_type: function.return_type.as_ref().map(|t| t.type_name.clone()),
                        block,
                        is_static: function.modifiers.is_static,
                        hidden: function.modifiers.is_hidden,
                        call: function
                            .constructor_call
                            .as_ref()
                            .map(|call| (call.kind, call.arguments.clone())),
                    });
                    if function.is_constructor {
                        ctors.push(def);
                    } else {
                        methods.push(def);
                    }
                }
            }
        }
        let class = Arc::new(ClassType {
            name: node.name.clone(),
            base,
            base_class,
            interfaces,
            props,
            methods,
            ctors,
            statics: RwLock::new(IndexMap::new()),
            source: source.clone(),
            file,
            state,
        });
        self.shared
            .classes
            .lock()
            .insert(fold_case(&node.name), class.clone());
        let as_type: TypeRef = class.clone();
        self.shared.types.define(as_type);
        self.initialize_statics(&class)?;
        Ok(())
    }

    /// Initializes the static properties of the class.
    fn initialize_statics(&mut self, class: &Arc<ClassType>) -> R<()> {
        for property in class.props.iter().filter(|p| p.is_static) {
            let value = match &property.initial {
                Some(expression) => {
                    self.frames.push(Frame::new(
                        class.source.clone(),
                        class.file.clone(),
                        &class.name,
                    ));
                    let result = self.eval_expr(expression);
                    self.frames.pop();
                    result?
                }
                None => self.default_for_declared(&property.ty),
            };
            let value = match &property.ty {
                Some(type_name) if !value.is_null() => {
                    let ty = self.resolve_type(type_name)?;
                    self.convert_value(&value, &ty)?
                }
                _ => value,
            };
            class
                .statics
                .write()
                .insert(fold_case(&property.name), value);
        }
        Ok(())
    }

    /// Returns the default value of the declared type.
    fn default_for_declared(&mut self, ty: &Option<TypeName>) -> Value {
        let Some(type_name) = ty else {
            return Value::Null;
        };
        let Ok(resolved) = self.resolve_type(type_name) else {
            return Value::Null;
        };
        match prim_of(resolved.full_name()) {
            Some(Prim::Str) => Value::Null,
            Some(Prim::Bool) => Value::Bool(false),
            Some(prim) if prim.is_numeric() => self
                .convert_prim(&Value::Int32(0), prim)
                .unwrap_or(Value::Null),
            _ => Value::Null,
        }
    }

    /// Picks the method that fits the arguments.
    fn pick_method(
        &mut self,
        candidates: &[Arc<MethodDef>],
        args: &[Value],
    ) -> Option<Arc<MethodDef>> {
        let mut fallback: Option<Arc<MethodDef>> = None;
        for method in candidates {
            if method.parameters.len() != args.len() {
                continue;
            }
            let mut exact = true;
            let mut convertible = true;
            for (parameter, arg) in method.parameters.iter().zip(args) {
                let declared = parameter
                    .attributes
                    .iter()
                    .find_map(|attribute| match attribute {
                        nurt_ps_syntax::ast::AttributeBaseAst::TypeConstraint(t) => {
                            Some(t.type_name.clone())
                        }
                        nurt_ps_syntax::ast::AttributeBaseAst::Attribute(_) => None,
                    });
                let Some(type_name) = declared else { continue };
                let Ok(ty) = self.resolve_type(&type_name) else {
                    convertible = false;
                    break;
                };
                if !ty.is_instance(arg) && !arg.is_null() {
                    exact = false;
                    if self.convert_value(arg, &ty).is_err() {
                        convertible = false;
                        break;
                    }
                }
            }
            if !convertible {
                continue;
            }
            if exact {
                return Some(method.clone());
            }
            if fallback.is_none() {
                fallback = Some(method.clone());
            }
        }
        fallback
    }

    /// Runs the method definition.
    fn run_method_def(
        &mut self,
        class: &Arc<ClassType>,
        method: &Arc<MethodDef>,
        this: Option<Value>,
        args: Vec<Value>,
    ) -> R<Vec<Value>> {
        let arguments: Vec<crate::binder::Arg> =
            args.into_iter().map(crate::binder::Arg::Value).collect();
        let name = format!("{}.{}", class.name, method.name);
        let mut stage = self.block_stage(&name, &method.block, arguments, false, false, None)?;
        stage.this = this;
        let returned = stage.set_method(&class.name);
        self.run_single_stage(Box::new(stage), Vec::new(), &mut Discard)?;
        let items = std::mem::take(&mut *returned.lock());
        Ok(items)
    }

    /// Returns the result of the method from the emitted items.
    fn method_result(&mut self, method: &MethodDef, mut items: Vec<Value>) -> R<Value> {
        let value = match items.len() {
            0 => Value::AutomationNull,
            1 => items.remove(0),
            _ => Value::array(items),
        };
        match &method.return_type {
            Some(type_name) => {
                let ty = self.resolve_type(type_name)?;
                if ty.full_name() == "System.Void" {
                    return Ok(Value::AutomationNull);
                }
                if value.is_null() {
                    return Ok(value);
                }
                Ok(self.convert_value(&value, &ty)?)
            }
            None => Ok(Value::AutomationNull),
        }
    }

    /// Creates the instance of the class.
    fn new_instance(&mut self, class: &Arc<ClassType>) -> R<Arc<ClassInstance>> {
        let instance = Arc::new(ClassInstance {
            ty: class.clone(),
            view: class.clone(),
            props: Arc::new(RwLock::new(IndexMap::new())),
        });
        let mut chain = class_chain(class);
        chain.reverse();
        for level in chain {
            for property in level.props.iter().filter(|p| !p.is_static) {
                let value = match &property.initial {
                    Some(expression) => {
                        self.frames.push(Frame::new(
                            level.source.clone(),
                            level.file.clone(),
                            &level.name,
                        ));
                        let result = self.eval_expr(expression);
                        self.frames.pop();
                        let value = result?;
                        match &property.ty {
                            Some(type_name) if !value.is_null() => {
                                let ty = self.resolve_type(type_name)?;
                                self.convert_value(&value, &ty)?
                            }
                            _ => value,
                        }
                    }
                    None => self.default_for_declared(&property.ty),
                };
                instance
                    .props
                    .write()
                    .insert(fold_case(&property.name), (property.name.clone(), value));
            }
        }
        Ok(instance)
    }

    /// Runs the constructor of the class.
    fn run_constructor(
        &mut self,
        class: &Arc<ClassType>,
        instance: &Value,
        args: Vec<Value>,
        depth: usize,
    ) -> R<()> {
        if depth > 32 {
            return Err(rt_err("The constructors call each other without end."));
        }
        let chosen = self.pick_method(&class.ctors, &args);
        let Some(ctor) = chosen else {
            if class.ctors.is_empty() && args.is_empty() {
                return self.run_base_constructor(class, instance, Vec::new(), depth);
            }
            return Err(Flow::from(arity_error("new", args.len())));
        };
        let mut base_args: Option<(ConstructorCallKind, Vec<Value>)> = None;
        if let Some((kind, expressions)) = &ctor.call {
            self.push_scope(false);
            let mut failure: Option<Flow> = None;
            for (parameter, value) in ctor.parameters.iter().zip(&args) {
                let name = parameter.name.variable_path.name.clone();
                self.set_plain(&name, value.clone());
            }
            let mut values = Vec::new();
            for expression in expressions {
                match self.eval_expr(expression) {
                    Ok(value) => values.push(value),
                    Err(flow) => {
                        failure = Some(flow);
                        break;
                    }
                }
            }
            self.pop_scope();
            if let Some(flow) = failure {
                return Err(flow);
            }
            base_args = Some((*kind, values));
        }
        match base_args {
            Some((ConstructorCallKind::This, values)) => {
                let class = class.clone();
                let ctors: Vec<Arc<MethodDef>> = class
                    .ctors
                    .iter()
                    .filter(|c| !Arc::ptr_eq(c, &ctor))
                    .cloned()
                    .collect();
                let other = self.pick_method(&ctors, &values);
                match other {
                    Some(other) => {
                        let mut local = (*class).clone_shallow();
                        local.ctors = vec![other];
                        self.run_constructor(&Arc::new(local), instance, values, depth + 1)?;
                    }
                    None => return Err(Flow::from(arity_error("new", values.len()))),
                }
            }
            Some((ConstructorCallKind::Base, values)) => {
                self.run_base_constructor(class, instance, values, depth)?
            }
            None => self.run_base_constructor(class, instance, Vec::new(), depth)?,
        }
        self.run_method_def(class, &ctor, Some(instance.clone()), args)?;
        Ok(())
    }

    /// Runs the constructor of the base class.
    fn run_base_constructor(
        &mut self,
        class: &Arc<ClassType>,
        instance: &Value,
        values: Vec<Value>,
        depth: usize,
    ) -> R<()> {
        if let Some(base) = &class.base_class {
            return self.run_constructor(&base.clone(), instance, values, depth + 1);
        }
        if class.is_exception()
            && let (Value::Instance(inner), Some(message)) = (instance, values.first())
            && let Some(object) = inner.as_any().downcast_ref::<ClassInstance>()
        {
            let text = self.text_of(message);
            object.props.write().insert(
                fold_case("Message"),
                ("Message".to_owned(), Value::from(text)),
            );
        }
        Ok(())
    }
}

impl ClassType {
    /// Returns a shallow copy of the class.
    fn clone_shallow(&self) -> ClassType {
        ClassType {
            name: self.name.clone(),
            base: self.base.clone(),
            base_class: self.base_class.clone(),
            interfaces: self.interfaces.clone(),
            props: Vec::new(),
            methods: self.methods.clone(),
            ctors: self.ctors.clone(),
            statics: RwLock::new(IndexMap::new()),
            source: self.source.clone(),
            file: self.file.clone(),
            state: self.state,
        }
    }
}

impl PsType for ClassType {
    /// Returns the full name of the class.
    fn full_name(&self) -> &str {
        &self.name
    }

    /// Returns the kind of the type.
    fn kind(&self) -> TypeKind {
        TypeKind::Class
    }

    /// Returns the base type of the class.
    fn base_type(&self) -> Option<TypeRef> {
        self.base.clone()
    }

    /// Returns the interfaces of the class.
    fn interfaces(&self) -> Vec<String> {
        self.interfaces.clone()
    }

    /// Returns whether the value is an instance of the class.
    fn is_instance(&self, value: &Value) -> bool {
        let Value::Instance(instance) = value else {
            return false;
        };
        let Some(object) = instance.as_any().downcast_ref::<ClassInstance>() else {
            return false;
        };
        class_chain(&object.ty).iter().any(|class| {
            class.name.eq_ignore_ascii_case(&self.name)
                || class
                    .interfaces
                    .iter()
                    .any(|i| i.eq_ignore_ascii_case(&self.name))
        })
    }

    /// Converts the value to an instance of the class.
    fn convert_from(
        &self,
        value: &Value,
        _cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let Value::Instance(instance) = value else {
            return Ok(None);
        };
        let Some(object) = instance.as_any().downcast_ref::<ClassInstance>() else {
            return Ok(None);
        };
        let target = class_chain(&object.ty)
            .into_iter()
            .find(|class| class.name.eq_ignore_ascii_case(&self.name));
        match target {
            Some(class) if !Arc::ptr_eq(&class, &object.ty) => {
                Ok(Some(Value::Instance(Arc::new(ClassInstance {
                    ty: object.ty.clone(),
                    view: class,
                    props: object.props.clone(),
                }))))
            }
            Some(_) => Ok(Some(value.clone())),
            None => Ok(None),
        }
    }

    /// Creates an instance of the class with the arguments.
    fn construct(&self, args: &[Value], cx: &mut dyn CallContext) -> Result<Value, RuntimeError> {
        let ip = runtime_of(cx)?;
        let Some(class) = ip.class_from_type(&self.name) else {
            return Err(RuntimeError::runtime(format!(
                "The class '{}' is not defined.",
                self.name
            )));
        };
        let result = (|| -> R<Value> {
            let instance = ip.new_instance(&class)?;
            let value = Value::Instance(instance);
            ip.run_constructor(&class, &value, args.to_vec(), 0)?;
            Ok(value)
        })();
        result.map_err(Flow::into_error)
    }

    /// Returns the value of the static member.
    fn get_static(
        &self,
        name: &str,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let ip = runtime_of(cx)?;
        let Some(class) = ip.class_from_type(&self.name) else {
            return Ok(None);
        };
        for level in class_chain(&class) {
            if let Some(value) = level.statics.read().get(&fold_case(name)) {
                return Ok(Some(value.clone()));
            }
        }
        Ok(None)
    }

    /// Sets the value of the static member.
    fn set_static(
        &self,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let ip = runtime_of(cx)?;
        let Some(class) = ip.class_from_type(&self.name) else {
            return Ok(false);
        };
        for level in class_chain(&class) {
            let declared = level
                .props
                .iter()
                .find(|p| p.is_static && p.name.eq_ignore_ascii_case(name));
            if let Some(property) = declared {
                let value = match &property.ty {
                    Some(type_name) => {
                        let ty = ip.resolve_type(type_name)?;
                        ip.convert_value(&value, &ty)?
                    }
                    None => value,
                };
                level.statics.write().insert(fold_case(name), value);
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Invokes the static method.
    fn invoke_static(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let ip = runtime_of(cx)?;
        let Some(class) = ip.class_from_type(&self.name) else {
            return Ok(None);
        };
        let candidates = class_methods(&class, name, true);
        if candidates.is_empty() {
            return Ok(None);
        }
        let result = (|| -> R<Value> {
            let Some(method) = ip.pick_method(&candidates, args) else {
                return Err(Flow::from(arity_error(name, args.len())));
            };
            let items = ip.run_method_def(&class, &method, None, args.to_vec())?;
            ip.method_result(&method, items)
        })();
        result.map(Some).map_err(Flow::into_error)
    }

    /// Returns the static members, which the view does not have.
    fn static_members(&self) -> Vec<MemberInfo> {
        Vec::new()
    }

    /// Returns the instance members, which the view does not have.
    fn instance_members(&self) -> Vec<MemberInfo> {
        Vec::new()
    }
}

impl ClassInstance {
    /// Returns the methods of the class with the name.
    fn class_and_methods(&self, name: &str) -> Vec<Arc<MethodDef>> {
        class_methods(&self.view, name, false)
    }

    /// Returns the property definition with the name.
    fn property_def(&self, name: &str) -> Option<(Arc<ClassType>, usize)> {
        for class in class_chain(&self.ty) {
            if let Some(index) = class
                .props
                .iter()
                .position(|p| !p.is_static && p.name.eq_ignore_ascii_case(name))
            {
                return Some((class, index));
            }
        }
        None
    }
}

impl NetInstance for ClassInstance {
    /// Returns the type of the instance.
    fn ps_type(&self) -> TypeRef {
        self.ty.clone()
    }

    /// Returns the instance for downcasting.
    fn as_any(&self) -> &dyn Any {
        self
    }

    /// Returns the value of the property.
    fn get_property(
        &self,
        name: &str,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        if let Some((_, value)) = self.props.read().get(&fold_case(name)) {
            return Ok(Some(value.clone()));
        }
        for class in class_chain(&self.ty) {
            if let Some(value) = class.statics.read().get(&fold_case(name)) {
                return Ok(Some(value.clone()));
            }
        }
        let _ = cx;
        Ok(None)
    }

    /// Sets the value of the property.
    fn set_property(
        &self,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some((class, index)) = self.property_def(name) else {
            return Ok(false);
        };
        let ip = runtime_of(cx)?;
        let Some(property) = class.props.get(index) else {
            return Ok(false);
        };
        let mut value = value;
        if let Some(type_name) = &property.ty {
            let ty = ip.resolve_type(type_name)?;
            if !value.is_null() || prim_of(ty.full_name()).is_some() {
                value = ip.convert_value(&value, &ty)?;
            }
        }
        for attribute in &property.validators {
            if let Some(validator) = ip.build_validator(attribute).map_err(Flow::into_error)? {
                let validator: Validator = validator;
                if let Err(detail) = ip.check_validator(&validator, &value) {
                    return Err(RuntimeError::new(
                        "System.Management.Automation.SetValueInvocationException",
                        format!("Exception setting \"{}\": \"{detail}\"", property.name),
                    )
                    .with_id("ExceptionWhenSetting")
                    .with_category(ErrorCategory::InvalidOperation));
                }
            }
        }
        self.props
            .write()
            .insert(fold_case(name), (property.name.clone(), value));
        Ok(true)
    }

    /// Invokes the method of the instance.
    fn invoke_method(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let candidates = self.class_and_methods(name);
        if candidates.is_empty() {
            let statics = class_methods(&self.view, name, true);
            if statics.is_empty() {
                return Ok(None);
            }
        }
        let ip = runtime_of(cx)?;
        let this = Value::Instance(Arc::new(ClassInstance {
            ty: self.ty.clone(),
            view: self.ty.clone(),
            props: self.props.clone(),
        }));
        let candidates = if candidates.is_empty() {
            class_methods(&self.view, name, true)
        } else {
            candidates
        };
        let result = (|| -> R<Value> {
            let Some(method) = ip.pick_method(&candidates, args) else {
                return Err(Flow::from(arity_error(name, args.len())));
            };
            let owner = class_chain(&self.ty)
                .into_iter()
                .find(|class| class.methods.iter().any(|m| Arc::ptr_eq(m, &method)))
                .unwrap_or_else(|| self.ty.clone());
            let this_value = if method.is_static {
                None
            } else {
                Some(this.clone())
            };
            let items = ip.run_method_def(&owner, &method, this_value, args.to_vec())?;
            ip.method_result(&method, items)
        })();
        result.map(Some).map_err(Flow::into_error)
    }

    /// Returns the members of the instance.
    fn members(&self) -> Vec<MemberInfo> {
        let mut members = Vec::new();
        for class in class_chain(&self.ty) {
            for property in &class.props {
                if property.hidden {
                    continue;
                }
                let type_name = type_name_text(&property.ty);
                let mut info = MemberInfo::property(
                    &property.name,
                    &format!("{type_name} {} {{get;set;}}", property.name),
                );
                info.is_static = property.is_static;
                members.push(info);
            }
            for method in &class.methods {
                if method.hidden {
                    continue;
                }
                let parameters: Vec<String> = method
                    .parameters
                    .iter()
                    .map(|p| format!("{} {}", "object", p.name.variable_path.name))
                    .collect();
                members.push(MemberInfo::method(
                    &method.name,
                    &format!(
                        "{} {}({})",
                        type_name_text(&method.return_type),
                        method.name,
                        parameters.join(", ")
                    ),
                ));
            }
        }
        members
    }

    /// Returns the text of the instance.
    fn to_text(&self, cx: &mut dyn CallContext) -> String {
        if !self.class_and_methods("ToString").is_empty()
            && let Ok(Some(value)) = self.invoke_method("ToString", &[], cx)
        {
            return cx.to_text(&value);
        }
        self.ty.name.clone()
    }

    /// Returns whether the instance equals the other value.
    fn equals(&self, other: &Value, cx: &mut dyn CallContext) -> bool {
        if self.class_and_methods("Equals").is_empty() {
            return false;
        }
        match self.invoke_method("Equals", std::slice::from_ref(other), cx) {
            Ok(Some(value)) => cx.to_bool(&value),
            _ => false,
        }
    }

    /// Compares the instance with the other value.
    fn compare(&self, other: &Value, cx: &mut dyn CallContext) -> Option<std::cmp::Ordering> {
        if self.class_and_methods("CompareTo").is_empty() {
            return None;
        }
        match self.invoke_method("CompareTo", std::slice::from_ref(other), cx) {
            Ok(Some(value)) => int_of(&value).map(|n| n.cmp(&0)),
            _ => None,
        }
    }

    fn dispose(&self) {}
}

impl ClassInstance {
    /// Whether the class of the instance derives from the type `name`.
    pub(crate) fn derives_from(&self, name: &str) -> bool {
        class_derives(&self.ty, name)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
