//! Minimal safe wrapper over the IOKit registry: iterate services of a class
//! and convert their CoreFoundation properties into plain Rust values.

use std::collections::BTreeMap;
use std::ffi::{CString, c_char};

use core_foundation::array::CFArray;
use core_foundation::base::{CFType, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::data::CFData;
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::string::CFString;
use core_foundation_sys::base::{CFGetTypeID, kCFAllocatorDefault};
use core_foundation_sys::dictionary::CFMutableDictionaryRef;

use super::ffi::*;

/// A CoreFoundation property value converted to Rust.
#[derive(Debug, Clone)]
pub enum Value {
    /// Integer CFNumber.
    Int(i64),
    /// Floating-point CFNumber.
    Float(f64),
    /// CFBoolean.
    Bool(bool),
    /// CFString.
    Str(String),
    /// Raw bytes from CFData.
    Data(#[allow(dead_code)] Vec<u8>),
    /// CFArray; elements that can't be converted are skipped.
    Array(Vec<Value>),
    /// CFDictionary with string keys; other keys are skipped.
    Dict(BTreeMap<String, Value>),
}

impl Value {
    /// Integer value; floats are truncated and bools map to 0/1. `None` for other types.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(v) => Some(*v),
            Value::Float(v) => Some(*v as i64),
            Value::Bool(b) => Some(*b as i64),
            _ => None,
        }
    }
    /// [`as_i64`](Self::as_i64) cast to `u64` (negative values wrap).
    pub fn as_u64(&self) -> Option<u64> {
        self.as_i64().map(|v| v as u64)
    }
    /// Numeric value as `f64`, or `None` if not a number.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(v) => Some(*v as f64),
            Value::Float(v) => Some(*v),
            _ => None,
        }
    }
    /// Bool value; integers are true when non-zero. `None` for other types.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            Value::Int(v) => Some(*v != 0),
            _ => None,
        }
    }
    /// String contents, or `None` if not a string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    /// Array elements, or `None` if not an array.
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }
    /// Dictionary entries, or `None` if not a dictionary.
    pub fn as_dict(&self) -> Option<&BTreeMap<String, Value>> {
        match self {
            Value::Dict(d) => Some(d),
            _ => None,
        }
    }
    /// Look up `key` if this is a dictionary; `None` otherwise or if missing.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_dict().and_then(|d| d.get(key))
    }
}

/// Recursively convert a CF object. Depth-limited to stay safe on odd data.
fn convert(obj: &CFType, depth: usize) -> Option<Value> {
    if depth > 8 {
        return None;
    }
    // SAFETY: obj wraps a valid CFTypeRef.
    let tid = unsafe { CFGetTypeID(obj.as_CFTypeRef()) };
    if tid == CFNumber::type_id() {
        let n = obj.downcast::<CFNumber>()?;
        // SAFETY: n is a valid CFNumber.
        if unsafe { core_foundation_sys::number::CFNumberIsFloatType(n.as_concrete_TypeRef()) } != 0
        {
            n.to_f64().map(Value::Float)
        } else {
            n.to_i64().map(Value::Int)
        }
    } else if tid == CFBoolean::type_id() {
        let b = obj.downcast::<CFBoolean>()?;
        Some(Value::Bool(b.into()))
    } else if tid == CFString::type_id() {
        let s = obj.downcast::<CFString>()?;
        Some(Value::Str(s.to_string()))
    } else if tid == CFData::type_id() {
        let d = obj.downcast::<CFData>()?;
        Some(Value::Data(d.bytes().to_vec()))
    } else if tid == CFArray::<CFType>::type_id() {
        // SAFETY: type id verified; get rule retains for the wrapper's lifetime.
        let a: CFArray<CFType> = unsafe { CFArray::wrap_under_get_rule(obj.as_CFTypeRef() as _) };
        let mut out = Vec::with_capacity(a.len() as usize);
        for item in a.iter() {
            if let Some(v) = convert(&item, depth + 1) {
                out.push(v);
            }
        }
        Some(Value::Array(out))
    } else if tid == CFDictionary::<CFType, CFType>::type_id() {
        // SAFETY: type id verified; get rule retains for the wrapper's lifetime.
        let d: CFDictionary<CFType, CFType> =
            unsafe { CFDictionary::wrap_under_get_rule(obj.as_CFTypeRef() as _) };
        let (keys, values) = d.get_keys_and_values();
        let mut out = BTreeMap::new();
        for (k, v) in keys.into_iter().zip(values) {
            // SAFETY: keys/values come from a live dictionary; wrap_under_get_rule
            // retains them for the lifetime of the wrapper.
            let k = unsafe { CFType::wrap_under_get_rule(k) };
            let v = unsafe { CFType::wrap_under_get_rule(v) };
            let Some(key) = k.downcast::<CFString>() else {
                continue;
            };
            if let Some(val) = convert(&v, depth + 1) {
                out.insert(key.to_string(), val);
            }
        }
        Some(Value::Dict(out))
    } else {
        None
    }
}

/// Convert any CoreFoundation object (dictionary keys must be strings).
pub fn to_value(obj: &CFType) -> Option<Value> {
    convert(obj, 0)
}

/// An owned IOKit registry entry, released on drop.
pub struct Entry(io_object_t);

impl Drop for Entry {
    fn drop(&mut self) {
        if self.0 != 0 {
            // SAFETY: we own one reference to this object.
            unsafe { IOObjectRelease(self.0) };
        }
    }
}

impl Entry {
    /// Fetch a single property by key without materialising the whole table.
    pub fn property(&self, key: &str) -> Option<Value> {
        let cf_key = CFString::new(key);
        // SAFETY: valid entry and key; returned object follows the create rule.
        let raw = unsafe {
            IORegistryEntryCreateCFProperty(
                self.0,
                cf_key.as_concrete_TypeRef(),
                kCFAllocatorDefault,
                0,
            )
        };
        if raw.is_null() {
            return None;
        }
        // SAFETY: raw is a +1 retained CFTypeRef.
        let obj = unsafe { CFType::wrap_under_create_rule(raw) };
        convert(&obj, 0)
    }

    /// Fetch all properties of the entry.
    pub fn properties(&self) -> Option<Value> {
        let mut dict: CFMutableDictionaryRef = std::ptr::null_mut();
        // SAFETY: out-pointer is valid; on success dict is +1 retained.
        let kr =
            unsafe { IORegistryEntryCreateCFProperties(self.0, &mut dict, kCFAllocatorDefault, 0) };
        if kr != KERN_SUCCESS || dict.is_null() {
            return None;
        }
        // SAFETY: dict is a +1 retained CFDictionary.
        let obj = unsafe { CFType::wrap_under_create_rule(dict as _) };
        convert(&obj, 0)
    }

    /// Registry entry name, or an empty string on failure.
    pub fn name(&self) -> String {
        let mut buf = [0 as c_char; 128];
        // SAFETY: io_name_t is 128 bytes.
        let kr = unsafe { IORegistryEntryGetName(self.0, buf.as_mut_ptr()) };
        if kr != KERN_SUCCESS {
            return String::new();
        }
        cchar_to_string(&buf)
    }

    /// Direct children in the IOService plane.
    pub fn children(&self) -> Vec<Entry> {
        let mut it: io_iterator_t = 0;
        let plane = c"IOService";
        // SAFETY: valid entry and out pointer.
        let kr = unsafe { IORegistryEntryGetChildIterator(self.0, plane.as_ptr(), &mut it) };
        if kr != KERN_SUCCESS {
            return Vec::new();
        }
        drain(it)
    }
}

fn drain(it: io_iterator_t) -> Vec<Entry> {
    let mut out = Vec::new();
    loop {
        // SAFETY: iterator is valid until released below.
        let obj = unsafe { IOIteratorNext(it) };
        if obj == 0 {
            break;
        }
        out.push(Entry(obj));
        if out.len() > 100_000 {
            break; // defensive bound
        }
    }
    // SAFETY: we own the iterator.
    unsafe { IOObjectRelease(it) };
    out
}

/// All services matching an IOKit class name.
pub fn services(class: &str) -> Vec<Entry> {
    let Ok(cname) = CString::new(class) else {
        return Vec::new();
    };
    // SAFETY: valid C string; the returned dictionary is consumed by
    // IOServiceGetMatchingServices.
    let matching = unsafe { IOServiceMatching(cname.as_ptr()) };
    if matching.is_null() {
        return Vec::new();
    }
    let mut it: io_iterator_t = 0;
    // SAFETY: matching is consumed regardless of outcome.
    let kr = unsafe { IOServiceGetMatchingServices(IO_MAIN_PORT_DEFAULT, matching as _, &mut it) };
    if kr != KERN_SUCCESS {
        return Vec::new();
    }
    drain(it)
}
