//! Power assertions: which processes are keeping the Mac (or its display)
//! awake. Same data as `pmset -g assertions`, via `IOPMCopyAssertionsByProcess`.

use std::collections::HashMap;

use core_foundation::base::{CFType, TCFType};
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation_sys::dictionary::CFDictionaryRef;
use serde::Serialize;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMCopyAssertionsByProcess(assertions_by_pid: *mut CFDictionaryRef) -> i32;
}

/// One power assertion held by a process.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Assertion {
    /// Assertion type (`AssertType`), e.g. "PreventUserIdleSystemSleep".
    pub kind: String,
    /// Name the process gave the assertion (`AssertName`); may be empty.
    pub name: String,
}

impl Assertion {
    /// Short label for the table, or None for assertions that don't block sleep.
    pub fn blocks(&self) -> Option<&'static str> {
        match self.kind.as_str() {
            "PreventUserIdleDisplaySleep" | "NoDisplaySleepAssertion" => Some("display"),
            "PreventUserIdleSystemSleep" | "PreventSystemSleep" | "NoIdleSleepAssertion" => {
                Some("system")
            }
            _ => None,
        }
    }
}

/// Current power assertions grouped by owning pid; empty if the call fails.
pub fn by_pid() -> HashMap<i32, Vec<Assertion>> {
    let mut out: HashMap<i32, Vec<Assertion>> = HashMap::new();
    let mut raw: CFDictionaryRef = std::ptr::null();
    // SAFETY: out-pointer is valid; on success raw is a +1 retained dictionary.
    let rc = unsafe { IOPMCopyAssertionsByProcess(&mut raw) };
    if rc != 0 || raw.is_null() {
        return out;
    }
    // SAFETY: raw follows the create rule.
    let dict: CFDictionary<CFType, CFType> = unsafe { CFDictionary::wrap_under_create_rule(raw) };
    let (keys, values) = dict.get_keys_and_values();
    for (k, v) in keys.into_iter().zip(values) {
        // SAFETY: keys/values are valid for the dictionary's lifetime; get rule retains.
        let k = unsafe { CFType::wrap_under_get_rule(k) };
        let v = unsafe { CFType::wrap_under_get_rule(v) };
        let Some(pid) = k.downcast::<CFNumber>().and_then(|n| n.to_i64()) else {
            continue;
        };
        let Some(list) = super::iokit::to_value(&v) else {
            continue;
        };
        for a in list.as_array().unwrap_or(&[]) {
            let kind = a
                .get("AssertType")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let name = a
                .get("AssertName")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            if !kind.is_empty() {
                out.entry(pid as i32)
                    .or_default()
                    .push(Assertion { kind, name });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn does_not_crash() {
        let m = super::by_pid();
        // powerd almost always holds at least one assertion.
        let _ = m.len();
    }
}
