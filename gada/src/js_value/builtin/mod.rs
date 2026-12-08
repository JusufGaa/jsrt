//! Built-in objects (Date, RegExp, Map, ...).

mod regexp;

use regexp::RegExpData;
use super::value::JsValue;

/// Private data for built-in classes, stored in `JsObject` via the
/// `internal` member of its payload union. Which variant is active is
/// decided by `JsClass`.
pub(crate) enum JsInternal {
    /// `Date`: millisecond timestamp (NaN = Invalid Date)
    Date(f64),
    /// `RegExp`: pattern + flags
    RegExp(RegExpData),
    /// `Map`: key-value pairs, insertion order
    Map(Vec<(JsValue, JsValue)>),
    /// `Set`: elements, insertion order
    Set(Vec<JsValue>),
    /// `ArrayBuffer` / `SharedArrayBuffer`: byte buffer
    ArrayBuffer(Vec<u8>),
    /// Host extension
    #[allow(dead_code)]
    Opaque(*mut std::ffi::c_void),
}

impl JsInternal {
    /// Frees the held `JsValue`s (explicit free semantics, see `value.rs`).
    pub(crate) fn free_payload(&mut self) {
        match self {
            JsInternal::Map(entries) => {
                for (k, v) in entries.drain(..) {
                    k.free_value();
                    v.free_value();
                }
            }
            JsInternal::Set(items) => {
                for v in items.drain(..) {
                    v.free_value();
                }
            }
            _ => {}
        }
    }

    /// Replay source: serialize the private data back into equivalent JS
    /// source, so the built-in object can be replayed when restoring a
    /// snapshot.
    ///
    /// Returns `None` when there is no faithful source form (`Opaque`
    /// host data); the caller decides how to fall back.
    pub(crate) fn to_source(&self) -> Option<String> {
        match self {
            JsInternal::Date(ms) => Some(format!("new Date({})", ms)),

            JsInternal::RegExp(data) => {
                Some(format!("/{}/{}", data.source, data.flags_string()))
            }

            JsInternal::Map(entries) => {
                let pairs: Vec<String> = entries
                    .iter()
                    .map(|(k, v)| format!("[{}, {}]", k.to_source(), v.to_source()))
                    .collect();
                Some(format!("new Map([{}])", pairs.join(", ")))
            }

            JsInternal::Set(items) => {
                let elems: Vec<String> = items.iter().map(JsValue::to_source).collect();
                Some(format!("new Set([{}])", elems.join(", ")))
            }

            // Replay via `Uint8Array` to keep the byte contents; take
            // `.buffer` so the class matches the original `ArrayBuffer`.
            JsInternal::ArrayBuffer(bytes) => {
                let elems: Vec<String> = bytes.iter().map(|b| b.to_string()).collect();
                Some(format!("new Uint8Array([{}]).buffer", elems.join(",")))
            }

            JsInternal::Opaque(_) => None,
        }
    }

    /// Node-like inspection of built-in objects. `fmt_value` formats a
    /// contained [`JsValue`] with cycle detection supplied by the caller.
    pub(crate) fn inspect(&self, mut fmt_value: impl FnMut(&JsValue) -> String) -> String {
        match self {
            JsInternal::Date(ms) => format_date(*ms),
            JsInternal::RegExp(data) => {
                format!("/{}/{}", data.source, data.flags_string())
            }
            JsInternal::Map(entries) => {
                let body = entries
                    .iter()
                    .map(|(k, v)| format!("{} => {}", fmt_value(k), fmt_value(v)))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("Map({}) {}", entries.len(), brace_body(body))
            }
            JsInternal::Set(items) => {
                let body = items
                    .iter()
                    .map(|v| fmt_value(v))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("Set({}) {}", items.len(), brace_body(body))
            }
            JsInternal::ArrayBuffer(bytes) => {
                let body = bytes
                    .iter()
                    .enumerate()
                    .map(|(i, b)| format!("{}: {}", i, b))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("ArrayBuffer({}) {}", bytes.len(), brace_body(body))
            }
            JsInternal::Opaque(_) => "Opaque {}".to_string(),
        }
    }
}

fn brace_body(body: String) -> String {
    if body.is_empty() {
        "{}".to_string()
    } else {
        format!("{{ {} }}", body)
    }
}

/// UTC ISO-8601 representation used by Node's `util.inspect(Date)`.
fn format_date(ms: f64) -> String {
    if !ms.is_finite() {
        return "Invalid Date".to_string();
    }
    let millis = ms as i64;
    let days = millis.div_euclid(86_400_000);
    let ms_of_day = millis.rem_euclid(86_400_000);

    // Howard Hinnant's civil-from-days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = year + i64::from(month <= 2);

    let hours = ms_of_day / 3_600_000;
    let minutes = (ms_of_day % 3_600_000) / 60_000;
    let seconds = (ms_of_day % 60_000) / 1_000;
    let millis_part = ms_of_day % 1_000;

    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        year, month, day, hours, minutes, seconds, millis_part
    )
}
