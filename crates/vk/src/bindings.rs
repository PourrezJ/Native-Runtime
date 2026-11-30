//! The card address ranges the driver binds and unbinds, as it reports them
//! (VK_EXT_device_address_binding_report, through a VK_EXT_debug_utils messenger): every
//! object's, the driver's own (descriptor pools, programs, command buffers' upload memory) as
//! well as buffers and pictures. Kept so a faulting address can be named: the object whose
//! range holds it now, or the most recent ones whose range held it before they were unbound.
//!
//! Addresses are compared on their low 48 bits: the driver's reports and the fault reports
//! may differ in the sign-extension of the top bits.

use ash::vk;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;
use std::time::Instant;

/// One range bound: (one past its end, the object's type, its handle, when bound).
type Bound = (u64, vk::ObjectType, u64, Instant);
/// One range unbound: (start, one past its end, the object's type, its handle, when unbound).
type Unbound = (u64, u64, vk::ObjectType, u64, Instant);

/// How many unbound ranges are kept, the most recent.
const KEPT: usize = 1 << 17;
const LOW48: u64 = (1 << 48) - 1;

#[derive(Default)]
pub struct Record {
    /// Live ranges by start; a start may hold several (objects aliasing one range).
    bound: BTreeMap<u64, Vec<Bound>>,
    unbound: VecDeque<Unbound>,
    pub binds: u64,
    pub unbinds: u64,
}

static RECORD: Mutex<Option<Record>> = Mutex::new(None);

impl Record {
    /// A range bound (`bind`) or unbound.
    pub fn note(&mut self, bind: bool, ty: vk::ObjectType, handle: u64, base: u64, size: u64) {
        let (start, now) = (base & LOW48, Instant::now());
        if bind {
            self.binds += 1;
            self.bound.entry(start).or_default().push((start + size, ty, handle, now));
            return;
        }
        self.unbinds += 1;
        if let Some(list) = self.bound.get_mut(&start) {
            if let Some(i) = list.iter().position(|b| b.2 == handle && b.1 == ty) {
                list.remove(i);
            }
            if list.is_empty() {
                self.bound.remove(&start);
            }
        }
        if self.unbound.len() == KEPT {
            self.unbound.pop_front();
        }
        self.unbound.push_back((start, start + size, ty, handle, now));
    }

    /// What holds `address`, in words: the live ranges over it, else the nearest live ones on
    /// either side and the most recent unbound ones that held it.
    pub fn holder(&self, address: u64) -> String {
        let a = address & LOW48;
        let said = |ty: vk::ObjectType, h: u64| format!("{ty:?} {h:#x}");
        let over: Vec<String> = self.bound.range(..=a).rev().take(256).flat_map(|(&s, l)| l.iter().filter(|b| b.0 > a).map(move |b| format!("{} at {s:#x}..{:#x} (+{:#x}, bound {:.3} s ago)", said(b.1, b.2), b.0, a - s, b.3.elapsed().as_secs_f64()))).take(4).collect();
        let gone: Vec<String> = self.unbound.iter().rev().filter(|u| (u.0..u.1).contains(&a)).take(4).map(|u| format!("{} at {:#x}..{:#x} unbound {:.3} s ago", said(u.2, u.3), u.0, u.1, u.4.elapsed().as_secs_f64())).collect();
        if !over.is_empty() {
            // Who held it before (a read through what was made for them reads the new holder's range).
            let before = if gone.is_empty() { String::new() } else { format!("; before, of the last {} unbound: {}", self.unbound.len(), gone.join(", ")) };
            return format!("{a:#x} is in the bound range of {}{before}", over.join(", "));
        }
        let below = self.bound.range(..=a).next_back().and_then(|(&s, l)| l.iter().max_by_key(|b| b.0).map(|b| format!("{} at {s:#x}..{:#x} ({:#x} bytes), the address {:#x} past its end", said(b.1, b.2), b.0, b.0 - s, a - b.0)));
        let above = self.bound.range(a + 1..).next().and_then(|(&s, l)| l.first().map(|b| format!("{} from {s:#x}, {:#x} above", said(b.1, b.2), s - a)));
        format!(
            "{a:#x} is in no bound range (nearest below: {}; nearest above: {}); of the last {} unbound, {}",
            below.unwrap_or_else(|| "none".into()),
            above.unwrap_or_else(|| "none".into()),
            self.unbound.len(),
            if gone.is_empty() { "none held it".to_string() } else { format!("these held it: {}", gone.join(", ")) }
        )
    }
}

/// `address` with its bits 39..36 moved to 47..44 (where an AMD fault register's top four
/// bits belong; some report them lower), when bits 47..40 are clear; else `address` itself.
pub fn top_nibble_moved(address: u64) -> u64 {
    let a = address & LOW48;
    if a >> 40 != 0 {
        return a;
    }
    (a & ((1 << 36) - 1)) | (((a >> 36) & 0xf) << 44)
}

/// The readings of a fault address worth trying, first the address as reported: AMD's fault
/// address has been seen reported at a 40-bit place for a 48-bit address (the driver's own
/// ranges start at 0x8000_0000_0000 and 0x8001_0000_0000, the faults at 0x80_xxxx_xxxx):
/// with its bits 39..36 moved to 47..44, and shifted up by eight bits.
pub fn readings(address: u64) -> Vec<(&'static str, u64)> {
    let a = address & LOW48;
    let mut out = vec![("as reported", a)];
    if a >> 40 == 0 {
        out.push(("with bits 39..36 as 47..44", top_nibble_moved(a)));
        out.push(("shifted up eight bits", (a << 8) & LOW48));
    }
    out
}

/// `Record::holder` over the process's record (said when there is none).
pub fn holder(address: u64) -> String {
    match &*RECORD.lock().unwrap_or_else(|e| e.into_inner()) {
        Some(r) => format!("{} ({} binds, {} unbinds reported)", r.holder(address), r.binds, r.unbinds),
        None => "the driver reported no address bindings".to_string(),
    }
}

/// The messenger's callback: each address-binding report noted; nothing else is looked at.
pub(crate) unsafe extern "system" fn reported(_severity: vk::DebugUtilsMessageSeverityFlagsEXT, types: vk::DebugUtilsMessageTypeFlagsEXT, data: *const vk::DebugUtilsMessengerCallbackDataEXT<'_>, _user: *mut std::ffi::c_void) -> vk::Bool32 {
    if !types.contains(vk::DebugUtilsMessageTypeFlagsEXT::DEVICE_ADDRESS_BINDING) || data.is_null() {
        return vk::FALSE;
    }
    unsafe {
        let d = &*data;
        // The binding's own data is in the chain after the callback data.
        let mut next = d.p_next as *const vk::BaseInStructure<'_>;
        while !next.is_null() && (*next).s_type != vk::StructureType::DEVICE_ADDRESS_BINDING_CALLBACK_DATA_EXT {
            next = (*next).p_next;
        }
        if next.is_null() {
            return vk::FALSE;
        }
        let b = &*(next as *const vk::DeviceAddressBindingCallbackDataEXT<'_>);
        let (ty, handle) = if d.object_count > 0 && !d.p_objects.is_null() { ((*d.p_objects).object_type, (*d.p_objects).object_handle) } else { (vk::ObjectType::UNKNOWN, 0) };
        let mut r = RECORD.lock().unwrap_or_else(|e| e.into_inner());
        r.get_or_insert_with(Record::default).note(b.binding_type == vk::DeviceAddressBindingTypeEXT::BIND, ty, handle, b.base_address, b.size);
    }
    vk::FALSE
}

/// Diagnostics: every live bound range, as (start, one past its end, object type, handle,
/// seconds since it was bound), addresses on their low 48 bits.
pub fn bound_ranges() -> Vec<(u64, u64, vk::ObjectType, u64, f64)> {
    match &*RECORD.lock().unwrap_or_else(|e| e.into_inner()) {
        Some(r) => r.bound.iter().flat_map(|(&s, l)| l.iter().map(move |b| (s, b.0, b.1, b.2, b.3.elapsed().as_secs_f64()))).collect(),
        None => Vec::new(),
    }
}

/// Diagnostics: every bind and unbind kept that overlaps `[address, address + len)`, oldest
/// first, in words (at most `most`, the latest).
pub fn history(address: u64, len: u64, most: usize) -> String {
    let (a, e) = (address & LOW48, (address & LOW48) + len);
    let g = RECORD.lock().unwrap_or_else(|e| e.into_inner());
    let Some(r) = &*g else { return "the driver reported no address bindings".into() };
    let mut all: Vec<(f64, String)> = Vec::new();
    for (&s, l) in r.bound.range(..e) {
        for b in l.iter().filter(|b| b.0 > a) {
            all.push((b.3.elapsed().as_secs_f64(), format!("bound {:?} {:#x} at {s:#x}..{:#x} {:.3} s ago (live)", b.1, b.2, b.0, b.3.elapsed().as_secs_f64())));
        }
    }
    for u in r.unbound.iter().filter(|u| u.0 < e && u.1 > a) {
        all.push((u.4.elapsed().as_secs_f64(), format!("unbound {:?} {:#x} at {:#x}..{:#x} {:.3} s ago", u.2, u.3, u.0, u.1, u.4.elapsed().as_secs_f64())));
    }
    all.sort_by(|x, y| y.0.partial_cmp(&x.0).unwrap_or(std::cmp::Ordering::Equal));
    let skip = all.len().saturating_sub(most);
    format!("{} events over {a:#x}..{e:#x} (the last {}): {}", all.len(), all.len() - skip, all[skip..].iter().map(|x| x.1.as_str()).collect::<Vec<_>>().join("; "))
}

/// The binds and unbinds the driver has reported so far (None: no report came).
pub fn counts() -> Option<(u64, u64)> {
    RECORD.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|r| (r.binds, r.unbinds))
}
