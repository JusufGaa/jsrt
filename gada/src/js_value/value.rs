use std::collections::HashMap;
use std::fmt;
use num_bigint::BigInt;

use super::atom::JsAtom;
use super::builtin::JsInternal;
use super::object::{JsClass, JsObject};
use super::rc::RefCount;
use super::symbol::JsSymbol;
use super::tag::JsTag;

/// Untagged payload of a [`JsValue`].
///
/// Which field is active is determined by the `tag` of the enclosing value.
/// Module-private on purpose: reading the wrong union member is UB, so
/// all access must go through `JsValue`'s checked accessors.
#[repr(C)]
#[derive(Clone, Copy)]
union JsValuePayload {
    int32: i32,
    uint32: u32,
    float64: f64,
    /// Refcounted heap cell (`RefCount<String>`, `RefCount<BigInt>`,
    /// `RefCount<JsObject>`), selected by a negative tag.
    ptr: *mut (),
}

/// A JavaScript value: 16-byte tagged union, mirroring QuickJS `JSValue`.
///
/// `JsValue` is `Copy`, so refcounted payloads are **not** automatically
/// duplicated: use [`JsValue::dup_value`] / [`JsValue::free_value`] to manage
/// reference counts (QuickJS `JS_DupValue` / `JS_FreeValue`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct JsValue {
    u: JsValuePayload,
    tag: i64,
}

impl JsValue {
    pub const NULL: JsValue = JsValue {
        u: JsValuePayload { int32: 0 },
        tag: JsTag::Null as i64,
    };

    pub const UNDEFINED: JsValue = JsValue {
        u: JsValuePayload { int32: 0 },
        tag: JsTag::Undefined as i64,
    };

    /// Uninitialized slot marker (QuickJS `JS_TAG_UNINITIALIZED`).
    pub const UNINITIALIZED: JsValue = JsValue {
        u: JsValuePayload { int32: 0 },
        tag: JsTag::Uninitialized as i64,
    };

    /// Exception marker with no payload.
    pub const EXCEPTION: JsValue = JsValue {
        u: JsValuePayload { int32: 0 },
        tag: JsTag::Exception as i64,
    };

    pub fn from_i32(v: i32) -> Self {
        JsValue {
            u: JsValuePayload { int32: v },
            tag: JsTag::Int as i64,
        }
    }

    pub fn from_u32(v: u32) -> Self {
        JsValue {
            u: JsValuePayload { uint32: v },
            tag: JsTag::Int as i64,
        }
    }

    pub fn from_bool(b: bool) -> Self {
        JsValue {
            u: JsValuePayload { int32: b as i32 },
            tag: JsTag::Bool as i64,
        }
    }

    pub fn from_f64(v: f64) -> Self {
        JsValue {
            u: JsValuePayload { float64: v },
            tag: JsTag::Float64 as i64,
        }
    }

    /// Box `s` into a refcounted heap cell (`RefCount<String>`).
    pub fn from_string(s: impl Into<String>) -> Self {
        JsValue {
            u: JsValuePayload {
                ptr: RefCount::<String>::new(s.into()) as *mut (),
            },
            tag: JsTag::String as i64,
        }
    }

    /// Box `v` into a refcounted heap cell (`RefCount<BigInt>`).
    pub fn from_bigint(v: BigInt) -> Self {
        JsValue {
            u: JsValuePayload {
                ptr: RefCount::<BigInt>::new(v) as *mut (),
            },
            tag: JsTag::BigInt as i64,
        }
    }

    /// Store an interned symbol (`&'static JsSymbol`). Symbols are
    /// immortal, so unlike strings/bigints/objects no refcounting is
    /// involved (see `symbol.rs`).
    pub fn from_symbol(sym: &'static JsSymbol) -> Self {
        JsValue {
            u: JsValuePayload {
                ptr: sym as *const JsSymbol as *mut (),
            },
            tag: JsTag::Symbol as i64,
        }
    }

    /// Box `obj` into a refcounted heap cell (`RefCount<JsObject>`).
    pub fn from_object(obj: JsObject) -> Self {
        JsValue {
            u: JsValuePayload {
                ptr: obj.into_cell(),
            },
            tag: JsTag::Object as i64,
        }
    }

    /// Create an array object holding `items`.
    pub fn from_array(items: Vec<JsValue>) -> Self {
        Self::from_object(JsObject::array(items))
    }

    /// Read the tag.
    ///
    /// # Safety
    /// The stored tag must always come from `JsTag as i64`.
    #[inline]
    pub(crate) fn tag(&self) -> JsTag {
        unsafe { std::mem::transmute(self.tag) }
    }

    /// True when the payload is a refcounted pointer, i.e. a negative tag.
    #[inline]
    pub fn is_refcounted(&self) -> bool {
        self.tag < 0
    }

    pub fn is_undefined(&self) -> bool {
        self.tag == JsTag::Undefined as i64
    }

    pub fn is_null(&self) -> bool {
        self.tag == JsTag::Null as i64
    }

    pub fn is_boolean(&self) -> bool {
        self.tag == JsTag::Bool as i64
    }

    /// True for both `Int` and `Float64` tags.
    pub fn is_number(&self) -> bool {
        self.tag == JsTag::Int as i64 || self.tag == JsTag::Float64 as i64
    }

    pub fn is_string(&self) -> bool {
        self.tag == JsTag::String as i64
    }

    pub fn is_bigint(&self) -> bool {
        self.tag == JsTag::BigInt as i64
    }

    pub fn is_symbol(&self) -> bool {
        self.tag == JsTag::Symbol as i64
    }

    pub fn is_object(&self) -> bool {
        self.tag == JsTag::Object as i64
    }

    pub fn as_i32(&self) -> Option<i32> {
        if self.tag == JsTag::Int as i64 {
            Some(unsafe { self.u.int32 })
        } else {
            None
        }
    }

    pub fn as_u32(&self) -> Option<u32> {
        if self.tag == JsTag::Int as i64 {
            Some(unsafe { self.u.uint32 })
        } else {
            None
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        if self.tag == JsTag::Float64 as i64 {
            Some(unsafe { self.u.float64 })
        } else {
            None
        }
    }

    /// Numeric view of any number tag (`Int` widens to f64).
    pub fn as_number(&self) -> Option<f64> {
        match self.tag() {
            JsTag::Int => self.as_i32().map(|v| v as f64),
            JsTag::Float64 => self.as_f64(),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        if self.tag == JsTag::Bool as i64 {
            Some(unsafe { self.u.int32 } != 0)
        } else {
            None
        }
    }

    pub fn as_string(&self) -> Option<&str> {
        if self.tag == JsTag::String as i64 {
            Some(unsafe { RefCount::<String>::data(self.u.ptr as *mut _) })
        } else {
            None
        }
    }

    pub fn as_bigint(&self) -> Option<&BigInt> {
        if self.tag == JsTag::BigInt as i64 {
            Some(unsafe { RefCount::<BigInt>::data(self.u.ptr as *mut _) })
        } else {
            None
        }
    }

    pub fn as_symbol(&self) -> Option<&'static JsSymbol> {
        if self.tag == JsTag::Symbol as i64 {
            // Symbols are leaked/interned for the program lifetime, so
            // the deref stays valid forever.
            Some(unsafe { &*(self.u.ptr as *const JsSymbol) })
        } else {
            None
        }
    }

    pub fn as_object(&self) -> Option<&JsObject> {
        if self.tag == JsTag::Object as i64 {
            Some(unsafe { RefCount::<JsObject>::data(self.u.ptr as *mut _) })
        } else {
            None
        }
    }

    /// Mutable object access.
    ///
    /// # Safety
    /// The caller must ensure no aliasing borrow of the same object.
    pub unsafe fn as_object_mut(&self) -> Option<&mut JsObject> {
        if self.tag == JsTag::Object as i64 {
            Some(unsafe { RefCount::<JsObject>::data_mut(self.u.ptr as *mut _) })
        } else {
            None
        }
    }

    /// Stable identity key of an object value (its refcounted cell
    /// pointer). Two object values with the same id alias the same
    /// object; `None` for non-object values.
    pub fn object_id(&self) -> Option<usize> {
        if self.is_object() {
            Some(unsafe { self.u.ptr as usize })
        } else {
            None
        }
    }

    /// Duplicate the value, incrementing the refcount of refcounted
    /// payloads (QuickJS `JS_DupValue`).
    pub fn dup_value(&self) -> Self {
        if self.is_refcounted() {
            unsafe {
                match self.tag() {
                    JsTag::String => RefCount::<String>::inc(self.u.ptr as *mut _),
                    JsTag::BigInt => RefCount::<BigInt>::inc(self.u.ptr as *mut _),
                    JsTag::Object => RefCount::<JsObject>::inc(self.u.ptr as *mut _),
                    _ => {}
                }
            }
        }
        *self
    }

    /// Release the value, decrementing the refcount and freeing the
    /// payload when it reaches zero (QuickJS `JS_FreeValue`).
    pub fn free_value(self) {
        if !self.is_refcounted() {
            return;
        }
        unsafe {
            match self.tag() {
                JsTag::String => RefCount::<String>::dec(self.u.ptr as *mut _),
                JsTag::BigInt => RefCount::<BigInt>::dec(self.u.ptr as *mut _),
                JsTag::Object => RefCount::<JsObject>::dec(self.u.ptr as *mut _),
                _ => {}
            }
        }
    }

    /// Replay source: serialize the value back into equivalent JS
    /// source, so it can be replayed by assigning the source to
    /// `globalThis` when restoring a snapshot.
    pub fn to_source(&self) -> String {
        if self.is_undefined() {
            return "undefined".into();
        }
        if self.is_null() {
            return "null".into();
        }
        if self.is_boolean() {
            return if self.as_bool().unwrap() { "true" } else { "false" }.into();
        }
        if self.is_number() {
            let n = self.as_number().unwrap();
            if n.is_nan() {
                return "Number.NaN".into();
            }
            if n.is_infinite() {
                return if n > 0.0 {
                    "Number.POSITIVE_INFINITY".into()
                } else {
                    "Number.NEGATIVE_INFINITY".into()
                };
            }
            return format!("{}", n);
        }
        if self.is_bigint() {
            return format!("{}n", self.as_bigint().unwrap());
        }
        if self.is_string() {
            return serde_json::to_string(self.as_string().unwrap_or("")).unwrap();
        }
        if self.is_object() {
            let obj = self.as_object().unwrap();
            match obj.class() {
                JsClass::Array => {
                    let items: Vec<String> = obj.elements().iter().map(JsValue::to_source).collect();
                    return format!("[{}]", items.join(","));
                }
                JsClass::Object | JsClass::Error => {
                    let props: Vec<String> = obj.props().iter().filter_map(|(key, value)| {
                        let key = key.as_str()?;
                        Some(format!("{}: {}", serde_json::to_string(key).unwrap(), value.to_source()))
                    }).collect();
                    return format!("{{{}}}", props.join(","));
                }
                // Built-in classes (Date / RegExp / Map / Set /
                // ArrayBuffer): the replay source is produced by their
                // private data in `JsInternal`. `Opaque` has no faithful
                // source form and falls back to `undefined`.
                _ => {
                    return obj
                        .internal()
                        .and_then(JsInternal::to_source)
                        .unwrap_or_else(|| "undefined".into());
                }
            }
        }

        "undefined".into()
    }
}

/// Node-like inspection of a [`JsValue`] graph.
///
/// Object identity is tracked with `stack` (the current ancestor chain)
/// and `circular_numbers` (one number per cyclic object, assigned on first
/// detection). A repeated object in a sibling position is printed in full,
/// like Node; only real ancestor references become `[Circular *N]`.
struct JsInspector {
    stack: Vec<usize>,
    circular_refs: Vec<usize>,
    circular_numbers: HashMap<usize, usize>,
}

impl JsInspector {
    fn new() -> Self {
        Self {
            stack: Vec::new(),
            circular_refs: Vec::new(),
            circular_numbers: HashMap::new(),
        }
    }

    fn inspect(&mut self, value: &JsValue, nested: bool) -> String {
        match value.tag() {
            JsTag::Int => value.as_i32().unwrap_or(0).to_string(),
            JsTag::Bool => (unsafe { value.u.int32 } != 0).to_string(),
            JsTag::Null => "null".to_string(),
            JsTag::Undefined | JsTag::Uninitialized => "undefined".to_string(),
            JsTag::Float64 => {
                let n = unsafe { value.u.float64 };
                if n.is_nan() {
                    "NaN".to_string()
                } else if n.is_infinite() {
                    if n > 0.0 { "Infinity" } else { "-Infinity" }.to_string()
                } else {
                    n.to_string()
                }
            }
            JsTag::String => {
                let s = value.as_string().unwrap_or("");
                if nested {
                    crate::utils::format_string(s, None)
                } else {
                    s.to_string()
                }
            }
            JsTag::BigInt => {
                let s = value
                    .as_bigint()
                    .map_or_else(String::new, |b| b.to_string());
                if nested {
                    format!("{}n", s)
                } else {
                    s
                }
            }
            // Matches `String(sym)`; implicit conversion must still throw.
            JsTag::Symbol => match value.as_symbol().and_then(JsSymbol::description) {
                Some(desc) => format!("Symbol({})", desc),
                None => "Symbol()".to_string(),
            },
            JsTag::Object => self.inspect_object(value),
            JsTag::Exception => "[exception]".to_string(),
            _ => "<unsupported tag>".to_string(),
        }
    }

    fn inspect_object(&mut self, value: &JsValue) -> String {
        let id = match value.object_id() {
            Some(id) => id,
            None => return "{}".to_string(),
        };

        if self.stack.contains(&id) {
            let number = if let Some(&n) = self.circular_numbers.get(&id) {
                n
            } else {
                let n = self.circular_numbers.len() + 1;
                self.circular_numbers.insert(id, n);
                n
            };
            self.circular_refs.push(id);
            return format!("[Circular *{}]", number);
        }

        self.stack.push(id);
        let refs_start = self.circular_refs.len();
        let body = self.inspect_object_body(value);
        self.stack.pop();

        if self.circular_refs[refs_start..].contains(&id) {
            format!("<ref *{}> {}", self.circular_numbers[&id], body)
        } else {
            body
        }
    }

    fn inspect_object_body(&mut self, value: &JsValue) -> String {
        let obj = value.as_object().unwrap();
        match obj.class() {
            JsClass::Array => {
                let body = obj
                    .elements()
                    .iter()
                    .map(|item| self.inspect(item, true))
                    .collect::<Vec<_>>()
                    .join(", ");
                if body.is_empty() {
                    "[]".to_string()
                } else {
                    format!("[ {} ]", body)
                }
            }
            JsClass::Object | JsClass::Error => {
                let mut props: Vec<_> = obj.props().iter().collect();
                props.sort_by_key(|(key, _)| key.id());
                let body = props
                    .into_iter()
                    .map(|(key, value)| {
                        format!("{}: {}", format_key(key), self.inspect(value, true))
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                brace_body(body)
            }
            _ => match obj.internal() {
                Some(internal) => {
                    let inspector = &mut *self;
                    internal.inspect(|value| inspector.inspect(value, true))
                }
                None => "{}".to_string(),
            },
        }
    }
}

/// Node quotes object keys that are not identifier names.
fn format_key(atom: &JsAtom) -> String {
    if let Some(key) = atom.as_str() {
        if is_identifier_name(key) {
            key.to_string()
        } else {
            crate::utils::format_string(key, None)
        }
    } else if let Some(sym) = atom.as_symbol() {
        format!("[Symbol({})]", sym.description().unwrap_or(""))
    } else {
        "?".to_string()
    }
}

fn is_identifier_name(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c == '_' || c == '$' || c.is_alphabetic() => {}
        _ => return false,
    }
    chars.all(|c| c == '_' || c == '$' || c.is_alphanumeric())
}

fn brace_body(body: String) -> String {
    if body.is_empty() {
        "{}".to_string()
    } else {
        format!("{{ {} }}", body)
    }
}

impl fmt::Display for JsValue {
    /// Node-like inspection for objects, `String(v)`-style rendering for
    /// primitives at the top level (so `println!("{}", value)` stays
    /// convenient for scalar results).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&JsInspector::new().inspect(self, false))
    }
}

impl fmt::Debug for JsValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.tag() {
            JsTag::String => write!(
                f,
                "String({})",
                crate::utils::format_string(self.as_string().unwrap_or(""), '"')
            ),
            JsTag::Object => f.write_str(&JsInspector::new().inspect(self, true)),
            JsTag::Symbol => write!(
                f,
                "Symbol({})",
                self.as_symbol()
                    .and_then(JsSymbol::description)
                    .map(|d| crate::utils::format_string(d, '"'))
                    .unwrap_or_default()
            ),
            _ => fmt::Display::fmt(self, f),
        }
    }
}

/// Convenience constructor mirroring the old JSON-tree API: build an
/// object directly from string-keyed properties (keys get interned as
/// string atoms).
impl From<HashMap<String, JsValue>> for JsValue {
    fn from(props: HashMap<String, JsValue>) -> Self {
        let mut obj = JsObject::new();
        obj.set_props(
            props
                .into_iter()
                .map(|(k, v)| (JsAtom::from_str(&k), v))
                .collect(),
        );
        JsValue::from_object(obj)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_object_uses_node_style() {
        let key = JsAtom::from_str("display_node_style_b_unique");
        let mut obj = JsObject::new();
        obj.props_mut().insert(key, JsValue::from_i32(3));
        assert_eq!(
            JsValue::from_object(obj).to_string(),
            "{ display_node_style_b_unique: 3 }"
        );
    }

    #[test]
    fn display_object_quotes_nested_strings() {
        let key = JsAtom::from_str("display_node_style_s_unique");
        let mut obj = JsObject::new();
        obj.props_mut().insert(key, JsValue::from_string("x"));
        assert_eq!(
            JsValue::from_object(obj).to_string(),
            "{ display_node_style_s_unique: 'x' }"
        );
    }

    #[test]
    fn display_object_cycle_matches_node_style() {
        let self_key = JsAtom::from_str("display_cycle_self_unique");
        let b_key = JsAtom::from_str("display_cycle_b_unique");
        let value = JsValue::from_object(JsObject::new());
        unsafe {
            let obj = value.as_object_mut().unwrap();
            obj.props_mut().insert(self_key, value.dup_value());
            obj.props_mut().insert(b_key, JsValue::from_i32(3));
        }
        assert_eq!(
            value.to_string(),
            "<ref *1> { display_cycle_self_unique: [Circular *1], display_cycle_b_unique: 3 }"
        );
    }

    #[test]
    fn display_array_cycle_matches_node_style() {
        let value = JsValue::from_array(Vec::new());
        unsafe {
            value
                .as_object_mut()
                .unwrap()
                .elements_mut()
                .push(value.dup_value());
        }
        assert_eq!(value.to_string(), "<ref *1> [ [Circular *1] ]");
    }

    #[test]
    fn display_shared_reference_is_not_circular() {
        let shared = JsValue::from_object(JsObject::new());
        let array = JsValue::from_array(vec![shared.dup_value(), shared.dup_value()]);
        assert_eq!(array.to_string(), "[ {}, {} ]");
    }
}
