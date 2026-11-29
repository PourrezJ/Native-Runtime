//! The card through Vulkan, with no Direct3D 12 between: the first brick of the native Linux
//! back end. It builds for Linux and for Windows alike and depends on no other crate here.
//!
//! What is here: the card is opened (`Card::open`), and its memory can be mapped at an address
//! we choose (`Card::map_at`, VK_EXT_map_memory_placed). That second thing is the memory model's
//! premise on Linux: a game GPU address is the processor address of the same bytes, so the
//! card's memory must sit at the address the game was given. On Windows the runtime gets there
//! by fencing the address space around the driver's own mapping; here the driver is told.
//!
//! `VICTORY_VK_CARD=<part of a name>` picks the card; unset, the discrete card with the most
//! memory of its own, else whatever there is (a software renderer included).

use ash::vk;
use std::ffi::{c_void, CStr};

pub type Res<T> = Result<T, String>;

fn said<T>(what: &str, r: Result<T, vk::Result>) -> Res<T> {
    r.map_err(|e| format!("vk: {what}: {e:?}"))
}

/// An opened card: one device, one queue that draws, computes and copies.
pub struct Card {
    _entry: ash::Entry,
    instance: ash::Instance,
    physical: vk::PhysicalDevice,
    pub device: ash::Device,
    pub queue: vk::Queue,
    pub family: u32,
    memory: vk::PhysicalDeviceMemoryProperties,
    name: String,
    /// VK_KHR_map_memory2 with VK_EXT_map_memory_placed, when the card has both.
    placed: Option<ash::khr::map_memory2::Device>,
    /// The line a placed mapping's address and size sit on (the card's own answer).
    placed_alignment: u64,
}

/// A card as the choice sees it: (name, discrete, bytes of its own memory).
fn seen(instance: &ash::Instance, p: vk::PhysicalDevice) -> (String, bool, u64) {
    let props = unsafe { instance.get_physical_device_properties(p) };
    let mem = unsafe { instance.get_physical_device_memory_properties(p) };
    let own = mem.memory_heaps[..mem.memory_heap_count as usize].iter().filter(|h| h.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL)).map(|h| h.size).max().unwrap_or(0);
    let name = props.device_name_as_c_str().map(|c| c.to_string_lossy().into_owned()).unwrap_or_default();
    (name, props.device_type == vk::PhysicalDeviceType::DISCRETE_GPU, own)
}

/// The card to open among `cards`: the first whose name holds `want`; with no `want`, the
/// discrete one with the most memory, else the one with the most memory.
fn choose(cards: &[(String, bool, u64)], want: Option<&str>) -> Option<usize> {
    match want {
        Some(w) => cards.iter().position(|c| c.0.to_lowercase().contains(&w.to_lowercase())),
        None => (0..cards.len()).max_by_key(|&i| (cards[i].1, cards[i].2)),
    }
}

impl Card {
    pub fn open() -> Res<Card> {
        Self::open_named(std::env::var("VICTORY_VK_CARD").ok().as_deref())
    }

    pub fn open_named(want: Option<&str>) -> Res<Card> {
        let entry = unsafe { ash::Entry::load() }.map_err(|e| format!("vk: no Vulkan loader on this system: {e}"))?;
        let app = vk::ApplicationInfo::default().application_name(c"victory-native").api_version(vk::API_VERSION_1_3);
        let instance = said("the instance", unsafe { entry.create_instance(&vk::InstanceCreateInfo::default().application_info(&app), None) })?;
        let physicals = said("the cards' list", unsafe { instance.enumerate_physical_devices() })?;
        let cards: Vec<_> = physicals.iter().map(|&p| seen(&instance, p)).collect();
        let Some(i) = choose(&cards, want) else {
            let names: Vec<&str> = cards.iter().map(|c| c.0.as_str()).collect();
            unsafe { instance.destroy_instance(None) };
            return Err(format!("vk: no card named like {want:?} among {names:?}"));
        };
        let physical = physicals[i];
        let families = unsafe { instance.get_physical_device_queue_family_properties(physical) };
        let need = vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE;
        let family = families.iter().position(|f| f.queue_flags.contains(need)).ok_or("vk: the card has no queue that draws and computes")? as u32;
        let have = said("the card's extensions", unsafe { instance.enumerate_device_extension_properties(physical) })?;
        let has = |n: &CStr| have.iter().any(|e| e.extension_name_as_c_str() == Ok(n));
        let placed = has(ash::khr::map_memory2::NAME) && has(ash::ext::map_memory_placed::NAME);
        let mut names = Vec::new();
        let mut placed_features = vk::PhysicalDeviceMapMemoryPlacedFeaturesEXT::default().memory_map_placed(true).memory_unmap_reserve(true);
        let mut placed_props = vk::PhysicalDeviceMapMemoryPlacedPropertiesEXT::default();
        let queues = [vk::DeviceQueueCreateInfo::default().queue_family_index(family).queue_priorities(&[1.0])];
        let mut info = vk::DeviceCreateInfo::default().queue_create_infos(&queues);
        if placed {
            names.extend([ash::khr::map_memory2::NAME.as_ptr(), ash::ext::map_memory_placed::NAME.as_ptr()]);
            let mut p2 = vk::PhysicalDeviceProperties2::default().push_next(&mut placed_props);
            unsafe { instance.get_physical_device_properties2(physical, &mut p2) };
            info = info.push_next(&mut placed_features);
        }
        let info = info.enabled_extension_names(&names);
        let device = said("the device", unsafe { instance.create_device(physical, &info, None) })?;
        let queue = unsafe { device.get_device_queue(family, 0) };
        let memory = unsafe { instance.get_physical_device_memory_properties(physical) };
        let placed_alignment = placed_props.min_placed_memory_map_alignment;
        let placed = placed.then(|| ash::khr::map_memory2::Device::new(&instance, &device));
        Ok(Card { _entry: entry, instance, physical, device, queue, family, memory, name: cards[i].0.clone(), placed, placed_alignment })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The line a placed mapping sits on; None when the card cannot place a mapping.
    pub fn placed_alignment(&self) -> Option<u64> {
        self.placed.as_ref().map(|_| self.placed_alignment.max(1))
    }

    /// The memory type among `allowed` (a requirement's bit mask) that has all of `flags`.
    pub fn memory_type(&self, allowed: u32, flags: vk::MemoryPropertyFlags) -> Option<u32> {
        (0..self.memory.memory_type_count).find(|&i| allowed & (1 << i) != 0 && self.memory.memory_types[i as usize].property_flags.contains(flags))
    }

    /// Memory of `size` bytes for `requirements`, with `flags`.
    pub fn allocate(&self, requirements: vk::MemoryRequirements, size: u64, flags: vk::MemoryPropertyFlags) -> Res<vk::DeviceMemory> {
        let ty = self.memory_type(requirements.memory_type_bits, flags).ok_or_else(|| format!("vk: no memory type with {flags:?} for this resource"))?;
        said("memory", unsafe { self.device.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(size.max(requirements.size)).memory_type_index(ty), None) })
    }

    /// All of `memory` (`size` bytes) mapped at `at`, an address range the caller holds (reserved,
    /// on the card's placed line): the mapping takes the range's place.
    ///
    /// # Safety
    /// `[at, at + size)` must be a range of this process that nothing else uses.
    pub unsafe fn map_at(&self, memory: vk::DeviceMemory, size: u64, at: *mut c_void) -> Res<()> {
        let Some(m) = &self.placed else {
            return Err(format!("vk: {} cannot map its memory at a chosen address (VK_EXT_map_memory_placed)", self.name));
        };
        let line = self.placed_alignment.max(1);
        if at as u64 % line != 0 || size % line != 0 {
            return Err(format!("vk: a placed mapping of {size:#x} bytes at {at:p} is off the card's {line:#x} line"));
        }
        let mut place = vk::MemoryMapPlacedInfoEXT::default().placed_address(at);
        let info = vk::MemoryMapInfoKHR::default().flags(vk::MemoryMapFlags::PLACED_EXT).memory(memory).offset(0).size(size).push_next(&mut place);
        let mut got = std::ptr::null_mut();
        let r = unsafe { (m.fp().map_memory2_khr)(m.device(), &info, &mut got) };
        match r {
            vk::Result::SUCCESS if got == at => Ok(()),
            vk::Result::SUCCESS => Err(format!("vk: asked a mapping at {at:p}, the card gave {got:p}")),
            e => Err(format!("vk: a placed mapping at {at:p}: {e:?}")),
        }
    }

    /// Record with `record`, submit, and wait until the card is done.
    pub fn run(&self, record: impl FnOnce(vk::CommandBuffer)) -> Res<()> {
        let d = &self.device;
        unsafe {
            let pool = said("a command pool", d.create_command_pool(&vk::CommandPoolCreateInfo::default().queue_family_index(self.family), None))?;
            let r = (|| {
                let list = said("a command list", d.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(pool).level(vk::CommandBufferLevel::PRIMARY).command_buffer_count(1)))?[0];
                said("begin", d.begin_command_buffer(list, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT)))?;
                record(list);
                said("end", d.end_command_buffer(list))?;
                let fence = said("a fence", d.create_fence(&vk::FenceCreateInfo::default(), None))?;
                let lists = [list];
                let r = said("submit", d.queue_submit(self.queue, &[vk::SubmitInfo::default().command_buffers(&lists)], fence)).and_then(|()| said("the wait for the card", d.wait_for_fences(&[fence], true, 10_000_000_000)));
                d.destroy_fence(fence, None);
                r
            })();
            d.destroy_command_pool(pool, None);
            r
        }
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
        let _ = self.physical;
    }
}

#[cfg(test)]
mod tests;
