//! Translated programs run on the card through Vulkan, their results compared with what the
//! console program computes: upstream's compute fixtures against the values its own test
//! expects, and a console pixel program against the reference executor of `shader`
//! (`shader::reference`, which runs the console code lane by lane as the console GPU does).
//!
//! The card is opened here with `ash` (re-exported by `crates/vk`) and not through `vk::Card`,
//! whose device turns on no descriptor indexing: these programs read the view heap as arrays of
//! descriptors (set 2). `ONYX_VK_CARD=<part of a name>` picks the card as `vk` does; unset,
//! the software renderer (llvmpipe) where there is one. With no Vulkan, or a card without the
//! features, each test says so and checks nothing on the card.
//!
//! Descriptor layouts are read from the SPIR-V itself (its `DescriptorSet`/`Binding`
//! decorations and variable types, [`reflect`]): the module notes' table is what a host builds.

use std::collections::BTreeMap;

use vk::ash;
use vk::ash::vk as v;

use super::tests::{self as t, through_engine};

/// How many descriptors each heap binding (a runtime array) has here.
const HEAP: u32 = 8;

struct Gpu {
    _entry: ash::Entry,
    instance: ash::Instance,
    device: ash::Device,
    queue: v::Queue,
    family: u32,
    memory: v::PhysicalDeviceMemoryProperties,
    name: String,
    /// VK_EXT_mesh_shader, where the card has it.
    mesh: Option<ash::ext::mesh_shader::Device>,
}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

/// The card with what the translated programs ask for, or why not.
fn gpu() -> Result<Gpu, String> {
    unsafe {
        let entry = ash::Entry::load().map_err(|e| format!("no Vulkan loader: {e}"))?;
        let app = v::ApplicationInfo::default().api_version(v::API_VERSION_1_3);
        let instance = entry.create_instance(&v::InstanceCreateInfo::default().application_info(&app), None).map_err(|e| format!("instance: {e:?}"))?;
        let cards = instance.enumerate_physical_devices().map_err(|e| format!("cards: {e:?}"))?;
        let name_of = |p: v::PhysicalDevice| instance.get_physical_device_properties(p).device_name_as_c_str().map(|c| c.to_string_lossy().into_owned()).unwrap_or_default();
        let want = std::env::var("ONYX_VK_CARD").ok().unwrap_or_else(|| "llvmpipe".into()).to_lowercase();
        let Some(&physical) = cards.iter().find(|&&p| name_of(p).to_lowercase().contains(&want)).or(cards.first()) else {
            instance.destroy_instance(None);
            return Err("no Vulkan card".into());
        };
        let name = name_of(physical);
        if instance.get_physical_device_properties(physical).api_version < v::API_VERSION_1_3 {
            instance.destroy_instance(None);
            return Err(format!("{name}: not Vulkan 1.3"));
        }
        let mut f11 = v::PhysicalDeviceVulkan11Features::default();
        let mut f12 = v::PhysicalDeviceVulkan12Features::default();
        let mut f13 = v::PhysicalDeviceVulkan13Features::default();
        let mut f2 = v::PhysicalDeviceFeatures2::default().push_next(&mut f11).push_next(&mut f12).push_next(&mut f13);
        instance.get_physical_device_features2(physical, &mut f2);
        let core = f2.features;
        let needed = [
            ("shaderDrawParameters", f11.shader_draw_parameters),
            ("runtimeDescriptorArray", f12.runtime_descriptor_array),
            ("descriptorBindingPartiallyBound", f12.descriptor_binding_partially_bound),
            ("shaderStorageBufferArrayNonUniformIndexing", f12.shader_storage_buffer_array_non_uniform_indexing),
            ("shaderDemoteToHelperInvocation", f13.shader_demote_to_helper_invocation),
            ("fragmentStoresAndAtomics", core.fragment_stores_and_atomics),
        ];
        if let Some((what, _)) = needed.iter().find(|(_, on)| *on != v::TRUE) {
            instance.destroy_instance(None);
            return Err(format!("{name}: no {what}"));
        }
        let family = instance
            .get_physical_device_queue_family_properties(physical)
            .iter()
            .position(|f| f.queue_flags.contains(v::QueueFlags::GRAPHICS | v::QueueFlags::COMPUTE))
            .ok_or("no queue that draws and computes")? as u32;
        let mut on11 = v::PhysicalDeviceVulkan11Features::default().shader_draw_parameters(true);
        let mut on12 = v::PhysicalDeviceVulkan12Features::default()
            .runtime_descriptor_array(true)
            .descriptor_binding_partially_bound(true)
            .shader_storage_buffer_array_non_uniform_indexing(true)
            .shader_sampled_image_array_non_uniform_indexing(f12.shader_sampled_image_array_non_uniform_indexing == v::TRUE)
            .shader_uniform_buffer_array_non_uniform_indexing(f12.shader_uniform_buffer_array_non_uniform_indexing == v::TRUE)
            .shader_float16(f12.shader_float16 == v::TRUE)
            .vulkan_memory_model(f12.vulkan_memory_model == v::TRUE)
            .vulkan_memory_model_device_scope(f12.vulkan_memory_model_device_scope == v::TRUE);
        let mut on13 = v::PhysicalDeviceVulkan13Features::default().shader_demote_to_helper_invocation(true);
        let features = v::PhysicalDeviceFeatures::default().fragment_stores_and_atomics(true).shader_int64(core.shader_int64 == v::TRUE);
        let queues = [v::DeviceQueueCreateInfo::default().queue_family_index(family).queue_priorities(&[1.0])];
        // Mesh programs, where the card has them.
        let has_mesh = instance.enumerate_device_extension_properties(physical).unwrap_or_default().iter().any(|e| e.extension_name_as_c_str() == Ok(ash::ext::mesh_shader::NAME)) && {
            let mut m = v::PhysicalDeviceMeshShaderFeaturesEXT::default();
            let mut f = v::PhysicalDeviceFeatures2::default().push_next(&mut m);
            instance.get_physical_device_features2(physical, &mut f);
            m.mesh_shader == v::TRUE
        };
        let mut on_mesh = v::PhysicalDeviceMeshShaderFeaturesEXT::default().mesh_shader(true);
        let names = [ash::ext::mesh_shader::NAME.as_ptr()];
        let mut info = v::DeviceCreateInfo::default().queue_create_infos(&queues).enabled_features(&features).push_next(&mut on11).push_next(&mut on12).push_next(&mut on13);
        if has_mesh {
            info = info.enabled_extension_names(&names).push_next(&mut on_mesh);
        }
        let device = instance.create_device(physical, &info, None).map_err(|e| format!("{name}: device: {e:?}"))?;
        let mesh = has_mesh.then(|| ash::ext::mesh_shader::Device::new(&instance, &device));
        let queue = device.get_device_queue(family, 0);
        let memory = instance.get_physical_device_memory_properties(physical);
        Ok(Gpu { _entry: entry, instance, device, queue, family, memory, name, mesh })
    }
}

/// A buffer the processor writes and reads, mapped.
struct Buf {
    buffer: v::Buffer,
    memory: v::DeviceMemory,
    ptr: *mut u32,
    dwords: usize,
}

impl Gpu {
    fn memory_type(&self, bits: u32, flags: v::MemoryPropertyFlags) -> u32 {
        (0..self.memory.memory_type_count).find(|&i| bits >> i & 1 != 0 && self.memory.memory_types[i as usize].property_flags.contains(flags)).expect("a memory type")
    }

    fn buffer(&self, data: &[u32]) -> Buf {
        unsafe {
            let size = (data.len().max(1) * 4) as u64;
            let usage = v::BufferUsageFlags::STORAGE_BUFFER | v::BufferUsageFlags::UNIFORM_BUFFER | v::BufferUsageFlags::TRANSFER_DST | v::BufferUsageFlags::TRANSFER_SRC;
            let buffer = self.device.create_buffer(&v::BufferCreateInfo::default().size(size).usage(usage), None).unwrap();
            let req = self.device.get_buffer_memory_requirements(buffer);
            let ty = self.memory_type(req.memory_type_bits, v::MemoryPropertyFlags::HOST_VISIBLE | v::MemoryPropertyFlags::HOST_COHERENT);
            let memory = self.device.allocate_memory(&v::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(ty), None).unwrap();
            self.device.bind_buffer_memory(buffer, memory, 0).unwrap();
            let ptr = self.device.map_memory(memory, 0, v::WHOLE_SIZE, v::MemoryMapFlags::empty()).unwrap() as *mut u32;
            std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
            Buf { buffer, memory, ptr, dwords: data.len().max(1) }
        }
    }

    /// A buffer of `data` for typed views, with a view of it as `format`.
    fn texel(&self, data: &[u32], format: v::Format) -> (Buf, v::BufferView) {
        unsafe {
            let size = (data.len().max(1) * 4) as u64;
            let usage = v::BufferUsageFlags::UNIFORM_TEXEL_BUFFER | v::BufferUsageFlags::STORAGE_TEXEL_BUFFER;
            let buffer = self.device.create_buffer(&v::BufferCreateInfo::default().size(size).usage(usage), None).unwrap();
            let req = self.device.get_buffer_memory_requirements(buffer);
            let ty = self.memory_type(req.memory_type_bits, v::MemoryPropertyFlags::HOST_VISIBLE | v::MemoryPropertyFlags::HOST_COHERENT);
            let memory = self.device.allocate_memory(&v::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(ty), None).unwrap();
            self.device.bind_buffer_memory(buffer, memory, 0).unwrap();
            let ptr = self.device.map_memory(memory, 0, v::WHOLE_SIZE, v::MemoryMapFlags::empty()).unwrap() as *mut u32;
            std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
            let view = self.device.create_buffer_view(&v::BufferViewCreateInfo::default().buffer(buffer).format(format).offset(0).range(v::WHOLE_SIZE), None).unwrap();
            (Buf { buffer, memory, ptr, dwords: data.len().max(1) }, view)
        }
    }

    fn read(&self, b: &Buf) -> Vec<u32> {
        unsafe { std::slice::from_raw_parts(b.ptr, b.dwords).to_vec() }
    }

    fn free(&self, b: Buf) {
        unsafe {
            self.device.destroy_buffer(b.buffer, None);
            self.device.free_memory(b.memory, None);
        }
    }

    /// Records with `f`, submits, waits.
    fn run(&self, f: impl FnOnce(v::CommandBuffer)) {
        unsafe {
            let d = &self.device;
            let pool = d.create_command_pool(&v::CommandPoolCreateInfo::default().queue_family_index(self.family), None).unwrap();
            let list = d.allocate_command_buffers(&v::CommandBufferAllocateInfo::default().command_pool(pool).level(v::CommandBufferLevel::PRIMARY).command_buffer_count(1)).unwrap()[0];
            d.begin_command_buffer(list, &v::CommandBufferBeginInfo::default()).unwrap();
            f(list);
            d.end_command_buffer(list).unwrap();
            let fence = d.create_fence(&v::FenceCreateInfo::default(), None).unwrap();
            let lists = [list];
            d.queue_submit(self.queue, &[v::SubmitInfo::default().command_buffers(&lists)], fence).unwrap();
            d.wait_for_fences(&[fence], true, 20_000_000_000).unwrap();
            d.destroy_fence(fence, None);
            d.destroy_command_pool(pool, None);
        }
    }

    fn module(&self, words: &[u32]) -> v::ShaderModule {
        unsafe { self.device.create_shader_module(&v::ShaderModuleCreateInfo::default().code(words), None).unwrap() }
    }
}

/// The descriptors a module declares: (set, binding) -> (type, count; a runtime array: [`HEAP`]).
fn reflect(w: &[u32]) -> BTreeMap<(u32, u32), (v::DescriptorType, u32)> {
    let mut sets = BTreeMap::new();
    let mut bindings = BTreeMap::new();
    let mut pointers = BTreeMap::new();
    let mut runtime = BTreeMap::new();
    let mut images = BTreeMap::new();
    let mut samplers = Vec::new();
    let mut vars = Vec::new();
    let mut i = 5;
    while i < w.len() {
        let (n, op) = ((w[i] >> 16) as usize, w[i] & 0xFFFF);
        let o = &w[i + 1..i + n];
        match op {
            71 if o[1] == 34 => {
                sets.insert(o[0], o[2]);
            }
            71 if o[1] == 33 => {
                bindings.insert(o[0], o[2]);
            }
            32 => {
                pointers.insert(o[0], (o[1], o[2]));
            }
            29 => {
                runtime.insert(o[0], o[1]);
            }
            25 => {
                images.insert(o[0], (o[2], o[6]));
            }
            26 => samplers.push(o[0]),
            59 => vars.push((o[1], o[0])),
            _ => {}
        }
        i += n;
    }
    let mut out = BTreeMap::new();
    for (var, ptr) in vars {
        let (Some(&set), Some(&binding)) = (sets.get(&var), bindings.get(&var)) else { continue };
        let (class, mut pointee) = pointers[&ptr];
        let mut count = 1;
        if let Some(&e) = runtime.get(&pointee) {
            pointee = e;
            count = HEAP;
        }
        let ty = match class {
            2 => v::DescriptorType::UNIFORM_BUFFER,
            12 => v::DescriptorType::STORAGE_BUFFER,
            _ if samplers.contains(&pointee) => v::DescriptorType::SAMPLER,
            _ => match images.get(&pointee) {
                Some(&(5, 1)) => v::DescriptorType::UNIFORM_TEXEL_BUFFER,
                Some(&(5, _)) => v::DescriptorType::STORAGE_TEXEL_BUFFER,
                Some(&(_, 1)) => v::DescriptorType::SAMPLED_IMAGE,
                _ => v::DescriptorType::STORAGE_IMAGE,
            },
        };
        out.insert((set, binding), (ty, count));
    }
    out
}

/// Descriptor sets for the bindings of `modules`: the layouts (sets 0-3, empty where unused),
/// the pool and the sets.
struct Sets {
    layouts: Vec<v::DescriptorSetLayout>,
    pool: v::DescriptorPool,
    sets: Vec<v::DescriptorSet>,
    kinds: BTreeMap<(u32, u32), (v::DescriptorType, u32)>,
}

impl Sets {
    fn new(g: &Gpu, modules: &[&[u32]]) -> Sets {
        let mut kinds = BTreeMap::new();
        for m in modules {
            kinds.extend(reflect(m));
        }
        unsafe {
            let mut layouts = Vec::new();
            for set in 0..4 {
                let list: Vec<v::DescriptorSetLayoutBinding> = kinds
                    .iter()
                    .filter(|((s, _), _)| *s == set)
                    .map(|(&(_, b), &(ty, n))| v::DescriptorSetLayoutBinding::default().binding(b).descriptor_type(ty).descriptor_count(n).stage_flags(v::ShaderStageFlags::ALL))
                    .collect();
                let flags: Vec<v::DescriptorBindingFlags> = list.iter().map(|_| v::DescriptorBindingFlags::PARTIALLY_BOUND).collect();
                let mut bf = v::DescriptorSetLayoutBindingFlagsCreateInfo::default().binding_flags(&flags);
                let info = v::DescriptorSetLayoutCreateInfo::default().bindings(&list).push_next(&mut bf);
                layouts.push(g.device.create_descriptor_set_layout(&info, None).unwrap());
            }
            let sizes: Vec<v::DescriptorPoolSize> = [
                v::DescriptorType::UNIFORM_BUFFER,
                v::DescriptorType::STORAGE_BUFFER,
                v::DescriptorType::SAMPLER,
                v::DescriptorType::SAMPLED_IMAGE,
                v::DescriptorType::STORAGE_IMAGE,
                v::DescriptorType::UNIFORM_TEXEL_BUFFER,
                v::DescriptorType::STORAGE_TEXEL_BUFFER,
            ]
            .into_iter()
            .map(|ty| v::DescriptorPoolSize { ty, descriptor_count: 64 })
            .collect();
            let pool = g.device.create_descriptor_pool(&v::DescriptorPoolCreateInfo::default().max_sets(4).pool_sizes(&sizes), None).unwrap();
            let sets = g.device.allocate_descriptor_sets(&v::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&layouts)).unwrap();
            Sets { layouts, pool, sets, kinds }
        }
    }

    /// Writes buffer `b` at (set, binding, element) as the binding's kind.
    fn buffer(&self, g: &Gpu, set: u32, binding: u32, element: u32, b: &Buf) {
        let (ty, _) = self.kinds[&(set, binding)];
        let info = [v::DescriptorBufferInfo { buffer: b.buffer, offset: 0, range: v::WHOLE_SIZE }];
        let w = v::WriteDescriptorSet::default().dst_set(self.sets[set as usize]).dst_binding(binding).dst_array_element(element).descriptor_type(ty).buffer_info(&info);
        unsafe { g.device.update_descriptor_sets(&[w], &[]) };
    }

    /// Writes typed buffer view `view` at (set, binding, element) as the binding's kind.
    fn texel(&self, g: &Gpu, set: u32, binding: u32, element: u32, view: v::BufferView) {
        let (ty, _) = self.kinds[&(set, binding)];
        let views = [view];
        let w = v::WriteDescriptorSet::default().dst_set(self.sets[set as usize]).dst_binding(binding).dst_array_element(element).descriptor_type(ty).texel_buffer_view(&views);
        unsafe { g.device.update_descriptor_sets(&[w], &[]) };
    }

    fn free(self, g: &Gpu) {
        unsafe {
            g.device.destroy_descriptor_pool(self.pool, None);
            for l in self.layouts {
                g.device.destroy_descriptor_set_layout(l, None);
            }
        }
    }
}

/// Runs compute module `w` in one group: the set-up `bind` writes the descriptors.
fn dispatch(g: &Gpu, w: &[u32], bind: impl FnOnce(&Sets)) {
    unsafe {
        let d = &g.device;
        let sets = Sets::new(g, &[w]);
        bind(&sets);
        let layout = d.create_pipeline_layout(&v::PipelineLayoutCreateInfo::default().set_layouts(&sets.layouts), None).unwrap();
        let module = g.module(w);
        let stage = v::PipelineShaderStageCreateInfo::default().stage(v::ShaderStageFlags::COMPUTE).module(module).name(c"main");
        let pipeline = d.create_compute_pipelines(v::PipelineCache::null(), &[v::ComputePipelineCreateInfo::default().stage(stage).layout(layout)], None).map_err(|e| e.1).unwrap()[0];
        g.run(|list| {
            d.cmd_bind_pipeline(list, v::PipelineBindPoint::COMPUTE, pipeline);
            d.cmd_bind_descriptor_sets(list, v::PipelineBindPoint::COMPUTE, layout, 0, &sets.sets, &[]);
            d.cmd_dispatch(list, 1, 1, 1);
        });
        d.destroy_pipeline(pipeline, None);
        d.destroy_shader_module(module, None);
        d.destroy_pipeline_layout(layout, None);
        sets.free(g);
    }
}

fn card() -> Option<Gpu> {
    match gpu() {
        Ok(g) => {
            eprintln!("card: {}", g.name);
            Some(g)
        }
        Err(e) => {
            eprintln!("no card for the SPIR-V programs ({e}): nothing run on a card");
            None
        }
    }
}

/// Upstream's scalar-load fixture on the card: three scalar loads of a table's raw SRV (eight
/// dwords at the root constant's offset, four at byte 8, sixteen at the second root constant
/// plus 4), each dword stored in turn to the table's raw UAV; the dwords upstream's own test
/// expects (all within the buffer here).
#[test]
fn upstreams_scalar_loads_run_on_the_card() {
    let Some(g) = card() else { return };
    let (h, spirv) = through_engine(&t::upstream_scalar_loads(), &[], &[]);
    let w = spirv.unwrap();
    // The table at heap slot 2: the SRV there, the UAV (8 dwords on) at slot 3.
    let (slot, s0, s1) = (2u32, 16u32, 12u32);
    let mut user = vec![0u32; (h.user_data_dwords().max(4) as usize).next_multiple_of(4)];
    for u in &h.user_data {
        user[u.index as usize] = match (u.root, u.index) {
            (crate::RootType::Table, _) => slot * 32,
            (_, 0) => s0,
            (_, 1) => s1,
            _ => 0,
        };
    }
    let data: Vec<u32> = (0..32u32).map(|i| 0x1111_1111u32.wrapping_mul(i + 1) ^ 0x8000_0000).collect();
    let (ub, src, dst) = (g.buffer(&user), g.buffer(&data), g.buffer(&[0u32; 32]));
    dispatch(&g, &w, |s| {
        s.buffer(&g, super::set::FIXED, super::binding::USER_DATA, 0, &ub);
        s.buffer(&g, super::set::VIEWS, super::binding::HEAP_BUFFER, slot, &src);
        s.buffer(&g, super::set::VIEWS, super::binding::HEAP_RW_BUFFER, slot + 1, &dst);
    });
    let out = g.read(&dst);
    let mut want = Vec::new();
    for (start, n) in [(s0, 8u32), (8, 4), (s1 + 4, 16)] {
        want.extend((0..n).map(|k| data[((start + 4 * k) / 4) as usize]));
    }
    assert_eq!(out[..28], want[..], "on {}", g.name);
    for b in [ub, src, dst] {
        g.free(b);
    }
}

/// A console compute loop on the card: each of 64 threads adds its id once per iteration of a
/// loop whose count is a root constant, and stores the sum.
#[test]
fn a_console_compute_loop_runs_on_the_card() {
    let Some(g) = card() else { return };
    let (h, spirv) = through_engine(&t::looping_compute(), &[], &[]);
    let w = spirv.unwrap();
    for n in [1u32, 5, 37] {
        let slot = 5u32;
        let mut user = vec![0u32; (h.user_data_dwords().max(4) as usize).next_multiple_of(4)];
        for u in &h.user_data {
            user[u.index as usize] = match u.root {
                crate::RootType::Table => slot * 32,
                _ if u.index == 0 => n,
                _ => 0,
            };
        }
        let (ub, dst) = (g.buffer(&user), g.buffer(&[0xDEAD_BEEFu32; 64]));
        dispatch(&g, &w, |s| {
            s.buffer(&g, super::set::FIXED, super::binding::USER_DATA, 0, &ub);
            s.buffer(&g, super::set::VIEWS, super::binding::HEAP_RW_BUFFER, slot, &dst);
        });
        let out = g.read(&dst);
        let want: Vec<u32> = (0..64u32).map(|t| t * n).collect();
        assert_eq!(out, want, "{n} iterations on {}", g.name);
        g.free(ub);
        g.free(dst);
    }
}

/// A lane array on the card (`lane_mirror`): lane 4 alone writes 37 into lane 6 of v1 and reads
/// lanes 6 and 9 back. The console gives 37 and 49 (lane 9's id + 40) whatever EXEC holds; a
/// lane read of a lane that does not run is undefined on the host, which on RADV gave what that
/// lane's register last held. It needs a card whose waves hold the console's 32 lanes (the
/// translation's `onyx wave 32`; llvmpipe's are 8 lanes, so the group is four host waves there
/// and a lane's write is not in the reader's wave): run on the card,
/// `ONYX_VK_CARD=6950 cargo test -p xlate --offline --lib a_lane_written -- --ignored`.
#[test]
#[ignore = "needs a card with waves of at least 32 lanes (ONYX_VK_CARD)"]
fn a_lane_written_and_read_by_number_where_one_lane_runs_reads_what_was_written() {
    let Some(g) = card() else { return };
    let (h, spirv) = through_engine(&t::lane_array_compute(false), &[], &[]);
    let w = spirv.unwrap();
    for _ in 0..8 {
        let slot = 5u32;
        let mut user = vec![0u32; (h.user_data_dwords().max(4) as usize).next_multiple_of(4)];
        for u in &h.user_data {
            if u.root == crate::RootType::Table {
                user[u.index as usize] = slot * 32;
            }
        }
        let (ub, dst) = (g.buffer(&user), g.buffer(&[0xDEAD_BEEFu32; 64]));
        dispatch(&g, &w, |s| {
            s.buffer(&g, super::set::FIXED, super::binding::USER_DATA, 0, &ub);
            s.buffer(&g, super::set::VIEWS, super::binding::HEAP_RW_BUFFER, slot, &dst);
        });
        let out = g.read(&dst);
        assert_eq!((out[4], out[36]), (37, 49), "lanes 6 and 9 read by lane 4 on {}", g.name);
        assert!(out.iter().enumerate().all(|(i, &x)| i == 4 || i == 36 || x == 0xDEAD_BEEF), "only lane 4 stores: {out:x?}");
        g.free(ub);
        g.free(dst);
    }
}

/// The f32 values the half conversion test converts: every one whose low 13 bits (those a
/// 16-bit float's normal drops) are 0x0000, 0x0001, 0x0fff, 0x1000 (a tie), 0x1001 or 0x1fff,
/// across all exponents, both signs and every other mantissa bit (zeros, f32 denormals, the
/// 16-bit floats' denormals and normals, the overflow to infinity, infinities, NaNs), then
/// pseudo-random ones: 2^22 values.
fn half_test_values() -> Vec<u32> {
    let mut v = Vec::with_capacity(1 << 22);
    for high in 0..1u32 << 19 {
        for low in [0x0000, 0x0001, 0x0fff, 0x1000, 0x1001, 0x1fff] {
            v.push(high << 13 | low);
        }
    }
    let mut x = 0x2545_f491_4f6c_dd1du64;
    while v.len() < 1 << 22 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.push((x >> 32) as u32);
    }
    v
}

/// The 16-bit float nearest to f32 `x`, ties to even (IEEE 754 roundTiesToEven): what the
/// console's `v_cvt_f16_f32` gives under its default MODE. From 65520 up (the bound IEEE rounds
/// by, 2^16 counting as the next value) infinity; below 2^-14, steps of 2^-24 (denormals). A
/// NaN is some NaN (`None`: its bits are the card's).
fn half_nearest(x: u32) -> Option<u16> {
    let sign = (x >> 16 & 0x8000) as u16;
    let a = x & 0x7fff_ffff;
    if a > 0x7f80_0000 {
        return None;
    }
    if a >= 0x477f_f000 {
        return Some(sign | 0x7c00);
    }
    if a < 0x3880_0000 {
        let steps = f64::from(f32::from_bits(a)) * f64::from(1u32 << 24);
        return Some(sign | steps.round_ties_even() as u16);
    }
    let (e, m) = (((a >> 23) - 127 + 15) as u16, a & 0x7f_ffff);
    let mut h = e << 10 | (m >> 13) as u16;
    let rest = m & 0x1fff;
    if rest > 0x1000 || rest == 0x1000 && h & 1 == 1 {
        h += 1;
    }
    Some(sign | h)
}

/// [`super::tests::half_conversion_compute`] (translated for a host of `fp16_rte` or not) run
/// over `values`: each dword converted in place, 2^18 per dispatch (4,096 turns of the loop,
/// a translated compute loop's cap).
fn convert_halves(g: &Gpu, rte: bool, values: &[u32]) -> Vec<u32> {
    let (h, spirv) = t::half_conversion(Some(rte));
    let w = spirv.unwrap_or_else(|e| panic!("{e}"));
    let slot = 5u32;
    let mut out = Vec::with_capacity(values.len());
    for part in values.chunks(1 << 18) {
        let mut user = vec![0u32; (h.user_data_dwords().max(4) as usize).next_multiple_of(4)];
        for u in &h.user_data {
            user[u.index as usize] = match u.root {
                crate::RootType::Table => slot * 32,
                _ if u.index == 0 => (part.len() / 64) as u32,
                _ => 0,
            };
        }
        let (ub, buf) = (g.buffer(&user), g.buffer(part));
        dispatch(g, &w, |s| {
            s.buffer(g, super::set::FIXED, super::binding::USER_DATA, 0, &ub);
            s.buffer(g, super::set::VIEWS, super::binding::HEAP_RW_BUFFER, slot, &buf);
        });
        out.extend(g.read(&buf));
        g.free(ub);
        g.free(buf);
    }
    out
}

/// The card's own conversion to 16-bit floats under the declared RoundingModeRTE (the
/// translation for a host of `fp16_rte`: OpFConvert) gives bit for bit what the software
/// rounding gives (the translation for any other host), and both the nearest half, ties to even
/// (NaN: a NaN, the two forms the same bits), over 2^22 values: ties, values a step of the f32
/// above and below them, the halves' denormals, the overflow to infinity, infinities, NaNs, both
/// signs, and pseudo-random ones. Run on the card:
/// `ONYX_VK_CARD=6950 cargo test -p xlate --offline --lib the_cards_half_conversion -- --ignored --nocapture`.
#[test]
#[ignore = "measures a card's rounding (ONYX_VK_CARD)"]
fn the_cards_half_conversion_under_the_declared_mode_is_the_software_roundings() {
    let Some(g) = card() else { return };
    let values = half_test_values();
    let soft = convert_halves(&g, false, &values);
    let host = convert_halves(&g, true, &values);
    let (mut differ, mut host_off, mut soft_off, mut nans, mut denormals, mut infinities) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    let mut shown = 0;
    for (k, &x) in values.iter().enumerate() {
        let (s, h) = (soft[k], host[k]);
        let want = half_nearest(x);
        let fits = |r: u32| r >> 16 == 0 && want.map_or(r & 0x7c00 == 0x7c00 && r & 0x3ff != 0, |w| r == u32::from(w));
        differ += usize::from(s != h);
        host_off += usize::from(!fits(h));
        soft_off += usize::from(!fits(s));
        nans += usize::from(want.is_none());
        denormals += usize::from(want.is_some_and(|w| w & 0x7c00 == 0 && w & 0x3ff != 0));
        infinities += usize::from(want.is_some_and(|w| w & 0x7fff == 0x7c00));
        if (s != h || !fits(h) || !fits(s)) && shown < 16 {
            shown += 1;
            eprintln!("{x:08x} ({}): software {s:04x}, host {h:04x}, nearest {want:04x?}", f32::from_bits(x));
        }
    }
    eprintln!(
        "{}: {} values ({nans} NaN, {denormals} rounding to a 16-bit denormal, {infinities} to an infinity): host against software {differ} differ; against the nearest half: host {host_off}, software {soft_off}",
        g.name,
        values.len()
    );
    assert_eq!((differ, host_off, soft_off), (0, 0, 0), "on {}", g.name);
}

/// The 16-bit float nearest to `n` * 2^-48, ties to even (`n` exact: a product of two halves
/// plus a half is a whole number of 2^-48).
fn half_of_exact(n: i128) -> u16 {
    let sign = if n < 0 { 0x8000u16 } else { 0 };
    let mag = n.unsigned_abs();
    let round = |m: u128, shift: u32| {
        let (q, r, half) = (m >> shift, m & ((1u128 << shift) - 1), 1u128 << (shift - 1));
        if r > half || r == half && q & 1 == 1 { q + 1 } else { q }
    };
    // below 2^-14: steps of 2^-24
    if mag < 1u128 << 34 {
        return sign | round(mag, 24) as u16;
    }
    let e = 127 - mag.leading_zeros() as i32 - 48;
    let mut q = round(mag, (e - 10 + 48) as u32);
    let mut e = e;
    if q == 2048 {
        q = 1024;
        e += 1;
    }
    if e + 15 >= 31 {
        return sign | 0x7c00;
    }
    sign | ((e + 15) as u16) << 10 | (q - 1024) as u16
}

/// A finite half as a whole number of 2^-24.
fn half_steps(h: u16) -> i128 {
    let (e, m) = (i128::from(h >> 10 & 31), i128::from(h & 0x3ff));
    let v = if e == 0 { m } else { (1024 + m) << (e - 1) };
    if h & 0x8000 != 0 { -v } else { v }
}

fn half_f32(h: u16) -> f32 {
    (half_steps(h) as f64 / f64::from(1u32 << 24)) as f32
}

/// The console's `v_fma_f16` / `v_pk_fma_f16` (a fused multiply-add, rounded once to 16 bits)
/// against the translation's, both forms (the host's conversion under RoundingModeRTE, and
/// the software rounding), over triples of finite halves: the ones where rounding the sum to f32
/// first and then to 16 bits gives another half (searched for here: the cases a translation
/// that rounds twice gets wrong) and pseudo-random ones. Run on the card:
/// `ONYX_VK_CARD=6950 cargo test -p xlate --offline --lib the_cards_half_fma -- --ignored --nocapture`.
#[test]
#[ignore = "measures a card's 16-bit float multiply-add (ONYX_VK_CARD)"]
fn the_cards_half_fma_is_the_consoles_single_rounding() {
    let Some(g) = card() else { return };
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    // a finite half of exponent field 1..=30 or a denormal, any sign
    let mut half = |r: u64| -> u16 {
        let h = r as u16 & 0xffff;
        if h & 0x7c00 == 0x7c00 { h & 0xbfff } else { h }
    };
    let (mut triples, mut hard) = (Vec::new(), 0usize);
    let twice = |a: u16, b: u16, c: u16| -> u16 {
        let s = half_f32(a) * half_f32(b) + half_f32(c);
        half_nearest(s.to_bits()).unwrap()
    };
    let exact = |a: u16, b: u16, c: u16| half_of_exact(half_steps(a) * half_steps(b) + (half_steps(c) << 24));
    while triples.len() < 1 << 18 {
        let r = next();
        // operands near one another in size make the sum's low bits matter
        let (a, b) = (half(r) & 0xbfff | 0x3800, half(r >> 16));
        let c = half(r >> 32);
        let t = (a, b, c);
        if twice(a, b, c) != exact(a, b, c) {
            hard += 1;
            triples.push(t);
        } else if triples.len() < hard * 4 {
            triples.push(t);
        }
    }
    eprintln!("{} triples, {hard} where rounding twice gives another half", triples.len());
    let records: Vec<u32> = triples.chunks(2).flat_map(|p| {
        let (l, h) = (p[0], p[1]);
        [u32::from(l.0) | u32::from(h.0) << 16, u32::from(l.1) | u32::from(h.1) << 16, u32::from(l.2) | u32::from(h.2) << 16, 0]
    }).collect();
    for (what, op) in [("v_fma_f16", t::V_FMA_F16), ("v_pk_fma_f16", t::V_PK_FMA_F16)] {
        for rte in [false, true] {
            let (h, spirv) = t::three_operand(&op, rte);
            let w = spirv.unwrap_or_else(|e| panic!("{e}"));
            let slot = 5u32;
            let mut out = Vec::new();
            for part in records.chunks(4 << 18) {
                let mut user = vec![0u32; (h.user_data_dwords().max(4) as usize).next_multiple_of(4)];
                for u in &h.user_data {
                    user[u.index as usize] = match u.root {
                        crate::RootType::Table => slot * 32,
                        _ if u.index == 0 => (part.len() / 4 / 64) as u32,
                        _ => 0,
                    };
                }
                let (ub, buf) = (g.buffer(&user), g.buffer(part));
                dispatch(&g, &w, |s| {
                    s.buffer(&g, super::set::FIXED, super::binding::USER_DATA, 0, &ub);
                    s.buffer(&g, super::set::VIEWS, super::binding::HEAP_RW_BUFFER, slot, &buf);
                });
                out.extend(g.read(&buf));
                g.free(ub);
                g.free(buf);
            }
            let (mut wrong, mut shown) = (0usize, 0);
            for (k, p) in triples.chunks(2).enumerate() {
                let got = out[4 * k + 3];
                let halves: &[(u16, u16, u16)] = if what == "v_pk_fma_f16" { p } else { &p[..1] };
                for (i, &(a, b, c)) in halves.iter().enumerate() {
                    let (want, have) = (exact(a, b, c), (got >> (16 * i)) as u16);
                    if want != have {
                        wrong += 1;
                        if shown < 8 {
                            shown += 1;
                            eprintln!("{what} ({}): {a:04x} * {b:04x} + {c:04x} = {have:04x}, the console's {want:04x} (rounded twice: {:04x})", if rte { "fp16_rte" } else { "software rounding" }, twice(a, b, c));
                        }
                    }
                }
            }
            let n = if what == "v_pk_fma_f16" { triples.len() } else { triples.len() / 2 };
            eprintln!("{}: {what}, {}: {n} results, {wrong} not the console's", g.name, if rte { "fp16_rte" } else { "software rounding" });
            assert_eq!(wrong, 0, "{what} on {}", g.name);
        }
    }
}

/// The console's 16-bit float additions and products (`v_add_f16`, `v_pk_add_f16`,
/// `v_pk_mul_f16`), each the exact result rounded once to nearest even, against both forms of
/// the translation, over pseudo-random finite halves (denormals among them). Run on the card:
/// `ONYX_VK_CARD=6950 cargo test -p xlate --offline --lib the_cards_half -- --ignored --nocapture`.
#[test]
#[ignore = "measures a card's 16-bit float arithmetic (ONYX_VK_CARD)"]
fn the_cards_half_additions_and_products_are_the_consoles() {
    let Some(g) = card() else { return };
    let mut x = 0x2545_f491_4f6c_dd1du64;
    let mut records = Vec::new();
    for k in 0..1u32 << 20 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let half = |h: u32| if h & 0x7c00 == 0x7c00 { h & 0xbfff } else { h };
        let finite = |w: u32| half(w & 0xffff) | half(w >> 16) << 16;
        // a quarter of the pairs of one size (sums that cancel, products near 1)
        let (a, mut b) = (finite(x as u32), finite((x >> 32) as u32));
        if k % 4 == 0 {
            b = b & 0x83ff_83ff | a & 0x7c00_7c00;
        }
        records.extend([a, b, 0, 0]);
    }
    // (an exact zero: +0, but -0 from two -0s added or a product of unlike signs)
    let exact_add = |a: u16, b: u16| match (half_steps(a) + half_steps(b)) << 24 {
        0 => a & b & 0x8000,
        n => half_of_exact(n),
    };
    let exact_mul = |a: u16, b: u16| match half_steps(a) * half_steps(b) {
        0 => (a ^ b) & 0x8000,
        n => half_of_exact(n),
    };
    for (what, op, packed) in [("v_add_f16", t::V_ADD_F16, false), ("v_add_f16 sdwa", t::V_ADD_F16_SDWA, false), ("v_pk_add_f16", t::V_PK_ADD_F16, true), ("v_pk_mul_f16", t::V_PK_MUL_F16, true)] {
        for rte in [false, true] {
            let (h, spirv) = t::three_operand(&op, rte);
            let w = spirv.unwrap_or_else(|e| panic!("{e}"));
            let slot = 5u32;
            let mut out = Vec::new();
            for part in records.chunks(4 << 18) {
                let mut user = vec![0u32; (h.user_data_dwords().max(4) as usize).next_multiple_of(4)];
                for u in &h.user_data {
                    user[u.index as usize] = match u.root {
                        crate::RootType::Table => slot * 32,
                        _ if u.index == 0 => (part.len() / 4 / 64) as u32,
                        _ => 0,
                    };
                }
                let (ub, buf) = (g.buffer(&user), g.buffer(part));
                dispatch(&g, &w, |s| {
                    s.buffer(&g, super::set::FIXED, super::binding::USER_DATA, 0, &ub);
                    s.buffer(&g, super::set::VIEWS, super::binding::HEAP_RW_BUFFER, slot, &buf);
                });
                out.extend(g.read(&buf));
                g.free(ub);
                g.free(buf);
            }
            let (mut wrong, mut n, mut shown) = (0usize, 0usize, 0);
            for (k, r) in records.chunks(4).enumerate() {
                for i in 0..if packed { 2 } else { 1 } {
                    let (a, b) = ((r[0] >> (16 * i)) as u16, (r[1] >> (16 * i)) as u16);
                    // (SDWA src1_sel:WORD_1: the high half of the second)
                    let b = if what.ends_with("sdwa") { (r[1] >> 16) as u16 } else { b };
                    let want = if what == "v_pk_mul_f16" { exact_mul(a, b) } else { exact_add(a, b) };
                    let have = (out[4 * k + 3] >> (16 * i)) as u16;
                    n += 1;
                    if want != have {
                        wrong += 1;
                        if shown < 8 {
                            shown += 1;
                            eprintln!("{what} ({}): {a:04x}, {b:04x}: {have:04x}, the console's {want:04x}", if rte { "fp16_rte" } else { "software rounding" });
                        }
                    }
                }
            }
            eprintln!("{}: {what}, {}: {n} results, {wrong} not the console's", g.name, if rte { "fp16_rte" } else { "software rounding" });
            assert_eq!(wrong, 0, "{what} on {}", g.name);
        }
    }
}

/// Chains of the console's 16-bit float instructions as the game's matrix programs use them,
/// each step rounded to 16 bits: a packed product whose halves are then added (`v_pk_mul_f16`,
/// `v_add_f16 ... src1_sel:WORD_1`), and a packed multiply-add of a rounded product
/// (`v_pk_mul_f16`, `v_pk_fma_f16`), and two additions (`v_add_f16 ... src1_sel:WORD_1`, then
/// `v_add_f16` of its result), against both forms of the translation. A host compiler that
/// skipped a rounding between two steps (a 16-bit result read back as the f32 it came from)
/// differs here: RADV 26.1.6 (RX 6950 XT) does, for the form of a host of `fp16_rte` (the two
/// additions: 47,826 of 262,144 results one step off; ACO feeds the first f32 sum straight into
/// `v_fma_mixlo_f16`, dropping the OpFConvert between): `fp16_rte` is not for that driver. Run on
/// the card:
/// `ONYX_VK_CARD=6950 cargo test -p xlate --offline --lib the_cards_half -- --ignored --nocapture`.
#[test]
#[ignore = "measures a card's 16-bit float arithmetic (ONYX_VK_CARD)"]
fn the_cards_half_chains_round_each_step() {
    let Some(g) = card() else { return };
    let mut x = 0x1234_5678_9abc_def1u64;
    let mut records = Vec::new();
    for _ in 0..1u32 << 18 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        // halves of moderate size (no overflow, few denormals)
        let h = |r: u64| (r as u32 & 0x87ff) | 0x3000;
        records.extend([h(x) | h(x >> 11) << 16, h(x >> 22) | h(x >> 33) << 16, 0, 0]);
    }
    let r16 = |n: i128, sign: u16| if n == 0 { sign } else { half_of_exact(n) };
    let mul = |a: u16, b: u16| r16(half_steps(a) * half_steps(b), (a ^ b) & 0x8000);
    let add = |a: u16, b: u16| r16((half_steps(a) + half_steps(b)) << 24, a & b & 0x8000);
    let fma = |a: u16, b: u16, c: u16| r16(half_steps(a) * half_steps(b) + (half_steps(c) << 24), 0);
    let mul_add: Vec<u32> = [t::V_PK_MUL_F16, [0x32 << 25 | 7 << 17 | 7 << 9 | 0xF9, 7 | 6 << 8 | 6 << 16 | 5 << 24]].concat();
    let mul_fma: Vec<u32> = [[0xCC00_0000 | 0x10 << 16 | 1 << 14 | 8, 3 << 27 | 261 << 9 | 260], [0xCC00_0000 | 0x0e << 16 | 1 << 14 | 7, 3 << 27 | 264 << 18 | 261 << 9 | 260]].concat();
    // v_add_f16 v8, v4, v4 src1_sel:WORD_1; v_mov_b32 v7, v5; v_add_f16 v7, v8, v7 (VOP2)
    let add_add: Vec<u32> = vec![0x32 << 25 | 8 << 17 | 4 << 9 | 0xF9, 4 | 6 << 8 | 6 << 16 | 5 << 24, 0x7E00_0000 | 7 << 17 | 1 << 9 | 261, 0x32 << 25 | 7 << 17 | 7 << 9 | 264];
    for (what, op) in [("v_pk_mul_f16, v_add_f16 sdwa", mul_add), ("v_pk_mul_f16, v_pk_fma_f16", mul_fma), ("v_add_f16 sdwa, v_add_f16", add_add)] {
        for rte in [false, true] {
            let (h, spirv) = t::three_operand(&op, rte);
            let w = spirv.unwrap_or_else(|e| panic!("{e}"));
            let slot = 5u32;
            let mut user = vec![0u32; (h.user_data_dwords().max(4) as usize).next_multiple_of(4)];
            for u in &h.user_data {
                user[u.index as usize] = match u.root {
                    crate::RootType::Table => slot * 32,
                    _ if u.index == 0 => (records.len() / 4 / 64) as u32,
                    _ => 0,
                };
            }
            let (ub, buf) = (g.buffer(&user), g.buffer(&records));
            dispatch(&g, &w, |s| {
                s.buffer(&g, super::set::FIXED, super::binding::USER_DATA, 0, &ub);
                s.buffer(&g, super::set::VIEWS, super::binding::HEAP_RW_BUFFER, slot, &buf);
            });
            let out = g.read(&buf);
            g.free(ub);
            g.free(buf);
            let (mut wrong, mut shown) = (0usize, 0);
            for (k, r) in records.chunks(4).enumerate() {
                let (a, b) = ([r[0] as u16, (r[0] >> 16) as u16], [r[1] as u16, (r[1] >> 16) as u16]);
                let got = out[4 * k + 3];
                let want = if what.ends_with("sdwa") {
                    u32::from(add(mul(a[0], b[0]), mul(a[1], b[1])))
                } else if what.starts_with("v_add_f16") {
                    u32::from(add(add(a[0], a[1]), b[0]))
                } else {
                    u32::from(fma(a[0], b[0], mul(a[0], b[0]))) | u32::from(fma(a[1], b[1], mul(a[1], b[1]))) << 16
                };
                let mask = if what.ends_with("sdwa") || what.starts_with("v_add_f16") { 0xffff } else { u32::MAX };
                if got & mask != want {
                    wrong += 1;
                    if shown < 6 {
                        shown += 1;
                        eprintln!("{what} ({}): {:08x}, {:08x}: {got:08x}, the console's {want:08x}", if rte { "fp16_rte" } else { "software rounding" }, r[0], r[1]);
                    }
                }
            }
            eprintln!("{}: {what}, {}: {} results, {wrong} not the console's", g.name, if rte { "fp16_rte" } else { "software rounding" }, records.len() / 4);
            assert_eq!(wrong, 0, "{what} on {}", g.name);
        }
    }
}

/// Draws a triangle over a `w` x `h` R32G32B32A32 picture with vertex program `vs` and pixel
/// program `ps`; the pixels (four floats each, as bits), rows top first. Uncovered pixels keep
/// the clear's -1234.
fn draw(g: &Gpu, vs: &[u32], ps: &[u32], w: u32, h: u32) -> Vec<[u32; 4]> {
    draw_with(g, vs, false, ps, w, h)
}

/// [`draw`] with the first stage a vertex program, or a mesh program (`mesh`: one group).
fn draw_with(g: &Gpu, vs: &[u32], mesh: bool, ps: &[u32], w: u32, h: u32) -> Vec<[u32; 4]> {
    unsafe {
        let d = &g.device;
        let format = v::Format::R32G32B32A32_SFLOAT;
        let image = d
            .create_image(
                &v::ImageCreateInfo::default()
                    .image_type(v::ImageType::TYPE_2D)
                    .format(format)
                    .extent(v::Extent3D { width: w, height: h, depth: 1 })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(v::SampleCountFlags::TYPE_1)
                    .usage(v::ImageUsageFlags::COLOR_ATTACHMENT | v::ImageUsageFlags::TRANSFER_SRC),
                None,
            )
            .unwrap();
        let req = d.get_image_memory_requirements(image);
        let mem = d.allocate_memory(&v::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(g.memory_type(req.memory_type_bits, v::MemoryPropertyFlags::DEVICE_LOCAL)), None).unwrap();
        d.bind_image_memory(image, mem, 0).unwrap();
        let range = v::ImageSubresourceRange { aspect_mask: v::ImageAspectFlags::COLOR, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: 1 };
        let view = d.create_image_view(&v::ImageViewCreateInfo::default().image(image).view_type(v::ImageViewType::TYPE_2D).format(format).subresource_range(range), None).unwrap();
        let attachment = [v::AttachmentDescription::default()
            .format(format)
            .samples(v::SampleCountFlags::TYPE_1)
            .load_op(v::AttachmentLoadOp::CLEAR)
            .store_op(v::AttachmentStoreOp::STORE)
            .initial_layout(v::ImageLayout::UNDEFINED)
            .final_layout(v::ImageLayout::TRANSFER_SRC_OPTIMAL)];
        let color = [v::AttachmentReference { attachment: 0, layout: v::ImageLayout::COLOR_ATTACHMENT_OPTIMAL }];
        let subpass = [v::SubpassDescription::default().pipeline_bind_point(v::PipelineBindPoint::GRAPHICS).color_attachments(&color)];
        let after = [v::SubpassDependency {
            src_subpass: 0,
            dst_subpass: v::SUBPASS_EXTERNAL,
            src_stage_mask: v::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            dst_stage_mask: v::PipelineStageFlags::TRANSFER,
            src_access_mask: v::AccessFlags::COLOR_ATTACHMENT_WRITE,
            dst_access_mask: v::AccessFlags::TRANSFER_READ,
            dependency_flags: v::DependencyFlags::empty(),
        }];
        let pass = d.create_render_pass(&v::RenderPassCreateInfo::default().attachments(&attachment).subpasses(&subpass).dependencies(&after), None).unwrap();
        let views = [view];
        let fb = d.create_framebuffer(&v::FramebufferCreateInfo::default().render_pass(pass).attachments(&views).width(w).height(h).layers(1), None).unwrap();
        let sets = Sets::new(g, &[vs, ps]);
        let layout = d.create_pipeline_layout(&v::PipelineLayoutCreateInfo::default().set_layouts(&sets.layouts), None).unwrap();
        let (vm, pm) = (g.module(vs), g.module(ps));
        let stages = [
            v::PipelineShaderStageCreateInfo::default().stage(if mesh { v::ShaderStageFlags::MESH_EXT } else { v::ShaderStageFlags::VERTEX }).module(vm).name(c"main"),
            v::PipelineShaderStageCreateInfo::default().stage(v::ShaderStageFlags::FRAGMENT).module(pm).name(c"main"),
        ];
        let vertex = v::PipelineVertexInputStateCreateInfo::default();
        let assembly = v::PipelineInputAssemblyStateCreateInfo::default().topology(v::PrimitiveTopology::TRIANGLE_LIST);
        let viewports = [v::Viewport { x: 0.0, y: 0.0, width: w as f32, height: h as f32, min_depth: 0.0, max_depth: 1.0 }];
        let scissors = [v::Rect2D { offset: v::Offset2D { x: 0, y: 0 }, extent: v::Extent2D { width: w, height: h } }];
        let viewport = v::PipelineViewportStateCreateInfo::default().viewports(&viewports).scissors(&scissors);
        let raster = v::PipelineRasterizationStateCreateInfo::default().polygon_mode(v::PolygonMode::FILL).cull_mode(v::CullModeFlags::NONE).line_width(1.0);
        let samples = v::PipelineMultisampleStateCreateInfo::default().rasterization_samples(v::SampleCountFlags::TYPE_1);
        let blend_att = [v::PipelineColorBlendAttachmentState::default().color_write_mask(v::ColorComponentFlags::RGBA)];
        let blend = v::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
        let info = v::GraphicsPipelineCreateInfo::default().stages(&stages);
        let info = if mesh { info } else { info.vertex_input_state(&vertex).input_assembly_state(&assembly) };
        let info = info
            .viewport_state(&viewport)
            .rasterization_state(&raster)
            .multisample_state(&samples)
            .color_blend_state(&blend)
            .layout(layout)
            .render_pass(pass)
            .subpass(0);
        let pipeline = d.create_graphics_pipelines(v::PipelineCache::null(), &[info], None).map_err(|e| e.1).unwrap()[0];
        let out = g.buffer(&vec![0u32; (w * h * 4) as usize]);
        g.run(|list| {
            let clear = [v::ClearValue { color: v::ClearColorValue { float32: [-1234.0; 4] } }];
            let begin = v::RenderPassBeginInfo::default().render_pass(pass).framebuffer(fb).render_area(scissors[0]).clear_values(&clear);
            d.cmd_begin_render_pass(list, &begin, v::SubpassContents::INLINE);
            d.cmd_bind_pipeline(list, v::PipelineBindPoint::GRAPHICS, pipeline);
            d.cmd_bind_descriptor_sets(list, v::PipelineBindPoint::GRAPHICS, layout, 0, &sets.sets, &[]);
            if mesh {
                g.mesh.as_ref().expect("mesh programs").cmd_draw_mesh_tasks(list, 1, 1, 1);
            } else {
                d.cmd_draw(list, 3, 1, 0, 0);
            }
            d.cmd_end_render_pass(list);
            let region = v::BufferImageCopy::default()
                .image_subresource(v::ImageSubresourceLayers { aspect_mask: v::ImageAspectFlags::COLOR, mip_level: 0, base_array_layer: 0, layer_count: 1 })
                .image_extent(v::Extent3D { width: w, height: h, depth: 1 });
            d.cmd_copy_image_to_buffer(list, image, v::ImageLayout::TRANSFER_SRC_OPTIMAL, out.buffer, &[region]);
        });
        let px = g.read(&out).chunks(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
        g.free(out);
        d.destroy_pipeline(pipeline, None);
        d.destroy_shader_module(vm, None);
        d.destroy_shader_module(pm, None);
        d.destroy_pipeline_layout(layout, None);
        sets.free(g);
        d.destroy_framebuffer(fb, None);
        d.destroy_render_pass(pass, None);
        d.destroy_image_view(view, None);
        d.destroy_image(image, None);
        d.free_memory(mem, None);
        px
    }
}

/// The console pixel program run by the reference executor for one row of 32 pixels (a wave
/// of 32, lane = column) with `setup` giving each lane's registers: the exported colour per
/// lane, as bits.
fn reference_row(native: &crate::native::NativeProgram, setup: impl Fn(&mut shader::reference::Wave, usize), params: Vec<[[u32; 3]; 4]>) -> Vec<[u32; 4]> {
    let mut code = native.code.clone();
    code.extend(shader::isa::S_CODE_END.to_le_bytes());
    let code = shader::isa::decode(&code).unwrap();
    let mut wave = shader::reference::Wave::new(32);
    for lane in 0..32 {
        setup(&mut wave, lane);
    }
    let mut mem = shader::reference::Memory::default();
    mem.params = params;
    let done = shader::reference::run(&code, wave, &mem, 10_000).unwrap();
    let e = done.exports.iter().find(|e| e.target == 0).expect("a colour export");
    (0..32).map(|l| [0, 1, 2, 3].map(|k| e.component(l, k).unwrap())).collect()
}

/// The console vertex and pixel programs translated together, drawn on the card; every pixel
/// is what the reference executor computes for the console pixel program at that pixel's
/// centre (SV_Position), bit for bit.
#[test]
fn a_console_vertex_and_pixel_program_draw_what_the_reference_computes() {
    let Some(g) = card() else { return };
    let (vi, vo) = t::full_screen_vertex_signatures();
    let (_, vs) = through_engine(&t::full_screen_vertex(), &vi, &vo);
    let (pi, po) = t::position_pixel_signatures();
    let ps_native = t::position_pixel();
    let (_, ps) = through_engine(&ps_native, &pi, &po);
    let (w, h) = (32u32, 8u32);
    let px = draw(&g, &vs.unwrap(), &ps.unwrap(), w, h);
    let mut checked = 0;
    for y in 0..h {
        let want = reference_row(
            &ps_native,
            |wave, lane| {
                wave.v[0][lane] = (lane as f32 + 0.5).to_bits();
                wave.v[1][lane] = (y as f32 + 0.5).to_bits();
            },
            Vec::new(),
        );
        for x in 0..w {
            let got = px[(y * w + x) as usize];
            assert_eq!(got, want[x as usize], "pixel ({x}, {y}) on {}: card {:?}, reference {:?}", g.name, got.map(f32::from_bits), want[x as usize].map(f32::from_bits));
            checked += 1;
        }
    }
    // (and both sides of the program's lane branch were taken: x * y doubled in even columns)
    let at = |x: u32, y: u32| f32::from_bits(px[(y * w + x) as usize][0]);
    assert_eq!((at(0, 1), at(1, 1)), (0.5 * 1.5 * 2.0, 1.5 * 1.5), "the even column doubled, the odd one not");
    eprintln!("{checked} pixels as the reference computes them on {}", g.name);
}

/// The console vertex program's TEXCOORD0 (its clip position) interpolated by the translated
/// pixel program (`v_interp_p1/p2`): at each pixel, what the reference executor computes from
/// the triangle's parameters and that pixel's barycentrics, within rounding (the card's
/// interpolation is its own), and the position the pixel stands at.
#[test]
fn a_console_interpolation_reads_what_the_vertex_program_wrote() {
    let Some(g) = card() else { return };
    let (vi, vo) = t::full_screen_vertex_signatures();
    let (_, vs) = through_engine(&t::full_screen_vertex(), &vi, &vo);
    let (pi, po) = t::interpolating_pixel_signatures();
    let ps_native = t::interpolating_pixel();
    let (_, ps) = through_engine(&ps_native, &pi, &po);
    let (w, h) = (32u32, 8u32);
    let px = draw(&g, &vs.unwrap(), &ps.unwrap(), w, h);
    // The triangle's TEXCOORD0 at its vertices (-1, -1), (3, -1), (-1, 3): P0, P1 - P0, P2 - P0.
    let params = vec![[[(-1f32).to_bits(), 4f32.to_bits(), 0f32.to_bits()], [(-1f32).to_bits(), 0f32.to_bits(), 4f32.to_bits()], [0; 3], [0; 3]]];
    for y in 0..h {
        let ndc = |p: u32, n: u32| (p as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        let want = reference_row(
            &ps_native,
            |wave, lane| {
                // i and j: the weights of vertices 1 and 2 at this pixel's centre
                wave.v[0][lane] = ((ndc(lane as u32, w) + 1.0) / 4.0).to_bits();
                wave.v[1][lane] = ((ndc(y, h) + 1.0) / 4.0).to_bits();
            },
            params.clone(),
        );
        for x in 0..w {
            let got = px[(y * w + x) as usize].map(f32::from_bits);
            let r = want[x as usize].map(f32::from_bits);
            for k in 0..4 {
                assert!((got[k] - r[k]).abs() <= 1e-5, "pixel ({x}, {y}) channel {k} on {}: card {got:?}, reference {r:?}", g.name);
            }
            assert!((got[0] - ndc(x, w)).abs() <= 1e-5 && (got[1] - ndc(y, h)).abs() <= 1e-5, "pixel ({x}, {y}): {got:?}");
        }
    }
}

/// What DXIL's definitions give for [`t::ops_program`]'s thread `t` (wave results from the
/// lane index and count the card reported: lanes of a wave are taken as consecutive threads).
fn ops_expected(t: u32, lane: u32, count: u32) -> Vec<u32> {
    let a = t.wrapping_mul(0x9E37_79B9);
    let ibfe = |w: u32, o: u32, v: u32, signed: bool| -> u32 {
        let (w, o) = (w & 31, o & 31);
        if w == 0 {
            0
        } else if w + o < 32 {
            let up = v << (32 - w - o);
            if signed { ((up as i32) >> (32 - w)) as u32 } else { up >> (32 - w) }
        } else if signed {
            ((v as i32) >> o) as u32
        } else {
            v >> o
        }
    };
    let bfi = |w: u32, o: u32, x: u32, y: u32| {
        let (w, o) = (w & 31, o & 31);
        let mask = ((1u32 << w) - 1) << o;
        (x << o & mask) | (y & !mask)
    };
    let shi = |x: i32| if x == 0 || x == -1 { u32::MAX } else { (if x < 0 { !x } else { x } as u32).leading_zeros() };
    let f = (t as i32 - 30) as f32 * 0.0625;
    let nmax = |x: f32, y: f32| if x.is_nan() { y } else if y.is_nan() { x } else { x.max(y) };
    let nmin = |x: f32, y: f32| if x.is_nan() { y } else if y.is_nan() { x } else { x.min(y) };
    let other = if t % 2 == 0 { f32::NAN } else { 0.25 };
    let sat = if t == 63 { 0.0 } else { f.clamp(0.0, 1.0) };
    // f's half: every f here is a multiple of 1/16 within [-1.875, 2.0625], exact in a half
    let half = {
        let b = f.to_bits();
        let sign = (b >> 31) << 15;
        if f == 0.0 {
            sign
        } else {
            let e = ((b >> 23) & 0xFF) as i32 - 127;
            sign | ((e + 15) as u32) << 10 | (b & 0x7F_FFFF) >> 13
        }
    };
    let f8 = f * 8.0;
    let first = t - lane;
    let wave: Vec<u32> = (first..first + count).filter(|&x| x < 64).collect();
    let before: Vec<u32> = (first..t).collect();
    let ballot = wave.iter().filter(|&&x| x % 2 == 1 && x - first < 32).fold(0u32, |m, &x| m | 1 << (x - first));
    vec![
        a.count_ones(),
        if a == 0 { u32::MAX } else { a.trailing_zeros() },
        if a == 0 { u32::MAX } else { a.leading_zeros() },
        shi(a as i32),
        a.reverse_bits(),
        ibfe(t, 7 * t, a, true),
        ibfe(t, 7 * t, a, false),
        bfi(t, 3 * t, a, !a),
        sat.to_bits(),
        nmax(f, other).to_bits(),
        nmin(f, other).to_bits(),
        f8.round_ties_even().to_bits(),
        f8.floor().to_bits(),
        f8.ceil().to_bits(),
        f8.trunc().to_bits(),
        (f8 - f8.floor()).to_bits(),
        f.to_bits(),
        half,
        a.min(1000 * t),
        (a as i32).max((1000 * t) as i32) as u32,
        a / (t + 1),
        a % (t + 1),
        (f * 100.0) as i32 as u32,
        ((t as i32 - 30) as f32).to_bits(),
        lane,
        count,
        first,
        wave.iter().sum(),
        before.iter().sum(),
        wave.iter().filter(|&&x| x % 2 == 1).count() as u32,
        before.iter().filter(|&&x| x % 2 == 1).count() as u32,
        ballot,
        u32::from(wave.contains(&5)),
        63 - t,
        (0..64).sum(),
    ]
}

/// The operations whose SPIR-V is more than one instruction, run on the card: every thread's
/// results are DXIL's definitions (computed here), the compare-exchange has one winner whose
/// value is its own, and the atomic adds' old values are 0 to 63 once each.
#[test]
fn the_operations_compute_dxils_definitions_on_the_card() {
    let Some(g) = card() else { return };
    let (_, w) = t::ops_program();
    let w = w.unwrap();
    let ops = t::OPS as usize;
    let (out, counter) = (g.buffer(&vec![0xDEAD_BEEFu32; 64 * ops]), g.buffer(&[0u32]));
    dispatch(&g, &w, |s| {
        s.buffer(&g, super::set::ROOT, 0, 0, &out);
        s.buffer(&g, super::set::ROOT, 1, 0, &counter);
    });
    let got = g.read(&out);
    let names = [
        "countbits", "firstbitLo", "firstbitHi", "firstbitSHi", "bfrev", "Ibfe", "Ubfe", "Bfi", "saturate", "FMax", "FMin", "round_ne", "round_ni", "round_pi", "round_z", "frc",
        "half and back", "half", "UMin", "SMax", "udiv", "urem", "fptosi", "sitofp", "lane index", "lane count", "first lane", "wave sum", "wave prefix sum", "odd count",
        "odd prefix count", "ballot", "any t = 5", "group-shared mirror", "group-shared atomic sum",
    ];
    let (mut winners, mut finals, mut olds) = (Vec::new(), Vec::new(), Vec::new());
    for t in 0..64u32 {
        let r = &got[t as usize * ops..(t as usize + 1) * ops];
        let (lane, count) = (r[24], r[25]);
        assert!(lane < count && count.is_power_of_two() && count <= 64, "thread {t}: lane {lane} of {count}");
        let want = ops_expected(t, lane, count);
        for (k, name) in names.iter().enumerate() {
            assert_eq!(r[k], want[k], "thread {t}: {name} on {} (card {:#x}, DXIL {:#x})", g.name, r[k], want[k]);
        }
        // the compare-exchange's win flag and the final value; the atomic add's old value
        if r[35] == 1 {
            winners.push(t);
        }
        finals.push(r[36]);
        olds.push(r[37]);
    }
    assert_eq!(winners.len(), 1, "one compare-exchange wins: {winners:?}");
    assert!(finals.iter().all(|&x| x == winners[0] + 1), "the winner's value everywhere: {finals:?}");
    olds.sort_unstable();
    assert_eq!(olds, (0..64).collect::<Vec<u32>>(), "each old value once");
    assert_eq!(g.read(&counter)[0], 64);
    eprintln!("{} operations x 64 threads as DXIL defines them on {}", names.len(), g.name);
    g.free(out);
    g.free(counter);
}

/// Upstream's triangle mesh program (a console mesh program: 32 lanes, each vertex its lane's
/// corner, primitive (0, 1, 2) over the whole target) drawn with the console pixel program of
/// the vertex test: every pixel as the reference executor computes the pixel program there.
#[test]
fn a_console_mesh_program_draws_what_the_reference_computes() {
    let Some(g) = card() else { return };
    if g.mesh.is_none() {
        eprintln!("{} has no mesh programs: nothing drawn", g.name);
        return;
    }
    // llvmpipe (Mesa with LLVM 19) draws nothing from a mesh program that writes its position
    // a channel at a time, as the translation does (one store per console export channel):
    // checked with glslang's own SPIR-V of the same GLSL written both ways (whole vector:
    // drawn; channel by channel: nothing). RADV draws both.
    if g.name.contains("llvmpipe") {
        eprintln!("{}: mesh programs writing the position by channel are not drawn by this renderer; nothing checked", g.name);
        return;
    }
    let (pi, po) = t::position_pixel_signatures();
    let ps_native = t::position_pixel();
    let (_, ps) = through_engine(&ps_native, &pi, &po);
    let ps = ps.unwrap();
    let (w, h) = (32u32, 8u32);
    // (the primitive plain, and with its edge flags: the same triangle)
    for prim in [0x0020_0400u32, 0x2028_0600] {
        let (native, outputs) = t::upstream_triangle_mesh(prim);
        let (_, ms) = through_engine(&native, &[], &outputs);
        let px = draw_with(&g, &ms.unwrap(), true, &ps, w, h);
        for y in 0..h {
            let want = reference_row(
                &ps_native,
                |wave, lane| {
                    wave.v[0][lane] = (lane as f32 + 0.5).to_bits();
                    wave.v[1][lane] = (y as f32 + 0.5).to_bits();
                },
                Vec::new(),
            );
            for x in 0..w {
                assert_eq!(px[(y * w + x) as usize], want[x as usize], "primitive {prim:#x}, pixel ({x}, {y}) on {}", g.name);
            }
        }
    }
    eprintln!("a mesh program's triangle drawn as the reference computes on {}", g.name);
}


/// A whole container through the public entry (`translate_spirv`) run on the card: each of 64
/// threads stores 3 x its id to the table's UAV, which the `.bind` contract places at heap slot
/// (user-data dword 4) / 32.
#[test]
fn a_container_through_the_public_entry_runs_on_the_card() {
    let Some(g) = card() else { return };
    let (h, spirv) = super::translate_spirv(&t::fspx_container()).unwrap();
    let w = spirv.unwrap();
    let slot = 6u32;
    let mut user = vec![0u32; (h.user_data_dwords().max(4) as usize).next_multiple_of(4)];
    for u in &h.user_data {
        if u.root == crate::RootType::Table {
            user[u.index as usize] = slot * 32;
        }
    }
    let (ub, dst) = (g.buffer(&user), g.buffer(&[0u32; 64]));
    dispatch(&g, &w, |s| {
        if s.kinds.contains_key(&(super::set::FIXED, super::binding::USER_DATA)) {
            s.buffer(&g, super::set::FIXED, super::binding::USER_DATA, 0, &ub);
        }
        s.buffer(&g, super::set::VIEWS, super::binding::HEAP_RW_BUFFER, slot, &dst);
    });
    assert_eq!(g.read(&dst), (0..64u32).map(|t| 3 * t).collect::<Vec<_>>(), "on {}", g.name);
    g.free(ub);
    g.free(dst);
}

/// The face network's tensor access (`compute_graph_ops`, X-736): each of 16 threads reads one
/// half with `buffer_load_format_d16_x` from table entry 0 (a typed view), stores the VGPR
/// whole to entry 2 (a raw view), and writes it back with `buffer_store_format_d16_xyzw` to
/// entry 1 (a typed view), at its thread id.
fn d16_table_copy() -> crate::native::NativeProgram {
    use crate::native::{ComputeIo, HwStage, StageIo};
    use t::{endpgm, int, sop1, vop1, vop2};
    let mubuf = |op: u32, idxen: bool, offen: bool, vdata: u32, vaddr: u32, srsrc: u32| [0x38 << 26 | op << 18 | u32::from(idxen) << 13 | u32::from(offen) << 12, 0x80 << 24 | (srsrc >> 2) << 16 | vdata << 8 | vaddr];
    let mut words = vec![
        sop1("s_mov_b32", 5, int(0)),  // s5 = 0 (the table pointer's high half)
        0xF408_0202, 0xFA00_0000,      // s_load_dwordx4 s[8:11], s[4:5], 0x0 (entry 0)
        0xF408_0302, 0xFA00_0020,      // s_load_dwordx4 s[12:15], s[4:5], 0x20 (entry 1)
        0xF408_0402, 0xFA00_0040,      // s_load_dwordx4 s[16:19], s[4:5], 0x40 (entry 2)
        vop1("v_mov_b32", 1, int(0)),  // v1 = 0
    ];
    words.extend(mubuf(128, true, false, 1, 0, 8)); // buffer_load_format_d16_x v1, v0, s[8:11], 0 idxen
    words.push(vop2("v_lshlrev_b32", 2, int(2), 0)); // v2 = thread id * 4
    words.extend(mubuf(28, false, true, 1, 2, 16)); // buffer_store_dword v1, v2, s[16:19], 0 offen
    words.push(vop1("v_mov_b32", 2, int(0))); // v2 = 0 (channels z and w)
    words.extend(mubuf(135, true, false, 1, 0, 12)); // buffer_store_format_d16_xyzw v[1:2], v0, s[12:15], 0 idxen
    words.push(endpgm());
    let table = |kind, at| crate::UsedResource { kind, root: crate::RootType::Table, table_offset_dwords: at, lower_bound: 0, stride: 4, dwords: 4, user_data: 4, slot: 1 };
    crate::native::NativeProgram {
        stage: HwStage::Cs,
        wave64: false,
        vgprs: 4,
        layout: vec![crate::RootParam { root: crate::RootType::Table, table_offset_dwords: 0, sgprs: 1, base_register: 0, user_data: 4, slot: 1 }],
        used: vec![table(crate::ResourceType::Srv, 0), table(crate::ResourceType::Uav, 8), table(crate::ResourceType::Uav, 16)],
        io: StageIo::Cs(ComputeIo { rsrc2: 5 << 1, threads: [16, 1, 1] }),
        code: t::bytes_of(&words),
    }
}

/// A `_d16` typed access through a table's view of an integer format passes the half's bits,
/// as the console's does (its format conversion of an integer is none): the face network keeps
/// its tensors in R16_UINT views in its operations' tables and reads and writes halves through
/// them (X-736; VIctory 4243a96a). Read through a float handle, an R16_UINT's 0x3C00 came back
/// as the float with those bits (a denormal) and its half as 0: every tensor read 0, the face's
/// mouth shapes never moved. The host's word for the view's slot (`SLOT_STRIDES`, bit 31 an
/// integer format) says which; a float view (R16_SFLOAT, no bit) keeps the conversion and
/// gives the same halves. On RADV (`ONYX_VK_CARD=AMD`), whose typed reads through a float
/// handle pass an integer view's bits.
#[test]
fn a_d16_access_through_an_integer_table_view_passes_the_halves_bits() {
    use crate::emit::{SLOT_STRIDES, VIEW_INTEGER};
    let Some(g) = card() else { return };
    let (h, spirv) = through_engine(&d16_table_copy(), &[], &[]);
    let w = spirv.unwrap();
    assert!(h.root_srvs.contains(&SLOT_STRIDES), "the program reads its views' words: {:?}", h.root_srvs);
    // The table at heap slot 1: entries at slots 1 (read), 2 (written typed) and 3 (written raw).
    let slot = 1u32;
    let mut user = vec![0u32; (h.user_data_dwords().max(4) as usize).next_multiple_of(4)];
    for u in &h.user_data {
        if u.root == crate::RootType::Table {
            user[u.index as usize] = slot * 32;
        }
    }
    // Integer: any bits, NaNs and denormals among them; float: halves the conversion keeps.
    let cases: [(&str, v::Format, u32, [u16; 16]); 2] = [
        ("R16_UINT", v::Format::R16_UINT, VIEW_INTEGER | 2, [0x3C00, 0xC000, 0x0001, 0x7E00, 0xFFFF, 0x8000, 0x3555, 0x7BFF, 0x0400, 0x1234, 0xABCD, 0x7C00, 0xFC00, 0x03FF, 0x5A5A, 0x0000]),
        ("R16_SFLOAT", v::Format::R16_SFLOAT, 2, [0x3C00, 0xC000, 0x3555, 0x7BFF, 0x0400, 0x1234, 0xABCD, 0x4900, 0xB800, 0x3800, 0x5A5A, 0x0000, 0x8000, 0x2E66, 0x4248, 0xD640]),
    ];
    for (name, format, word, halves) in cases {
        let packed: Vec<u32> = halves.chunks(2).map(|p| u32::from(p[0]) | u32::from(p[1]) << 16).collect();
        let mut words = vec![0u32; 8];
        words[slot as usize] = word;
        words[slot as usize + 1] = word;
        let (ub, table, raw) = (g.buffer(&user), g.buffer(&words), g.buffer(&[0xDEAD_BEEFu32; 16]));
        let (src, src_view) = g.texel(&packed, format);
        let (dst, dst_view) = g.texel(&[0u32; 8], format);
        dispatch(&g, &w, |s| {
            s.buffer(&g, super::set::FIXED, super::binding::USER_DATA, 0, &ub);
            if s.kinds.contains_key(&(super::set::ROOT, u32::from(SLOT_STRIDES))) {
                s.buffer(&g, super::set::ROOT, u32::from(SLOT_STRIDES), 0, &table);
            }
            s.texel(&g, super::set::VIEWS, super::binding::image(false, 0, super::binding::SHAPE_BUFFER), slot, src_view);
            s.texel(&g, super::set::VIEWS, super::binding::image(true, 0, super::binding::SHAPE_BUFFER), slot + 1, dst_view);
            s.buffer(&g, super::set::VIEWS, super::binding::HEAP_RW_BUFFER, slot + 2, &raw);
        });
        let read: Vec<u32> = g.read(&raw).iter().map(|x| x & 0xFFFF).collect();
        assert_eq!(read, halves.map(u32::from), "{name}: the halves read, on {}", g.name);
        assert_eq!(g.read(&dst), packed, "{name}: the halves written back, on {}", g.name);
        unsafe {
            g.device.destroy_buffer_view(src_view, None);
            g.device.destroy_buffer_view(dst_view, None);
        }
        for b in [ub, table, raw, src, dst] {
            g.free(b);
        }
    }
}

/// Threads that hand each other values through a typed view across a group barrier: 1,024
/// threads (32 host waves), each first reads a slot of some other wave (thread id * 7 mod
/// 1,024; 0 yet, so every wave's unit has most lines cached), then, after a barrier, writes its
/// own slot, and after a second barrier reads its partner's (thread id * 13 + 5 mod 1,024) and
/// stores it plus the first read. The console's group of 16 waves shares one cache and
/// reads the partner's write; on RADV a group runs over both compute units of a work-group
/// processor, and under the GLSL memory model (where a texel buffer's `Coherent` is dropped) a
/// thread re-read the line its unit cached at its first read: the face network's
/// FormulaOperation read 0 or an old value in a tenth of its results (run l-fo2). The
/// program takes the Vulkan memory model and each view access its availability or visibility
/// (`uav_exchange`).
#[test]
fn threads_exchanging_through_a_view_across_a_group_barrier_read_each_others_writes() {
    use crate::emit::{SLOT_STRIDES, VIEW_INTEGER};
    let (h, spirv) = through_engine(&exchange_program(), &[], &[]);
    let w = spirv.unwrap();
    // The module's memory model is Vulkan's, and every view read names its visibility.
    let model = w.windows(3).any(|x| x == [0x0003_000E, 0, 3]);
    assert!(model, "OpMemoryModel Logical Vulkan");
    let Some(g) = card() else { return };
    let slot = 1u32;
    let mut user = vec![0u32; (h.user_data_dwords().max(4) as usize).next_multiple_of(4)];
    for u in &h.user_data {
        if u.root == crate::RootType::Table {
            user[u.index as usize] = slot * 32;
        }
    }
    let mut words = vec![0u32; 8];
    words[slot as usize] = VIEW_INTEGER | 4;
    words[slot as usize + 1] = VIEW_INTEGER | 4;
    for run in 0..4 {
        let (ub, table) = (g.buffer(&user), g.buffer(&words));
        let (ex, ex_view) = g.texel(&[0u32; 1024], v::Format::R32_UINT);
        let (out, out_view) = g.texel(&[0u32; 1024], v::Format::R32_UINT);
        dispatch(&g, &w, |s| {
            s.buffer(&g, super::set::FIXED, super::binding::USER_DATA, 0, &ub);
            if s.kinds.contains_key(&(super::set::ROOT, u32::from(SLOT_STRIDES))) {
                s.buffer(&g, super::set::ROOT, u32::from(SLOT_STRIDES), 0, &table);
            }
            s.texel(&g, super::set::VIEWS, super::binding::image(true, 0, super::binding::SHAPE_BUFFER), slot, ex_view);
            s.texel(&g, super::set::VIEWS, super::binding::image(true, 0, super::binding::SHAPE_BUFFER), slot + 1, out_view);
        });
        let read = g.read(&out);
        let wrong: Vec<(usize, u32)> = read.iter().enumerate().filter(|&(t, &x)| x != (t as u32 * 13 + 5) % 1024 + 1).map(|(t, &x)| (t, x)).take(8).collect();
        assert!(wrong.is_empty(), "run {run}: threads that did not read their partner's write (thread, value): {wrong:?}, on {}", g.name);
        unsafe {
            g.device.destroy_buffer_view(ex_view, None);
            g.device.destroy_buffer_view(out_view, None);
        }
        for b in [ub, table, ex, out] {
            g.free(b);
        }
    }
}

/// The exchange: table entry 0 the shared slots, entry 1 the results (typed views, R32_UINT).
fn exchange_program() -> crate::native::NativeProgram {
    use crate::native::{ComputeIo, HwStage, StageIo};
    use t::{endpgm, int, sop1, vop1, vop2};
    let mubuf = |op: u32, vdata: u32, vaddr: u32, srsrc: u32| [0x38 << 26 | op << 18 | 1 << 13, 0x80 << 24 | (srsrc >> 2) << 16 | vdata << 8 | vaddr];
    let mut words = vec![
        sop1("s_mov_b32", 5, int(0)), // s5 = 0 (the table pointer's high half)
        0xF408_0202, 0xFA00_0000,     // s_load_dwordx4 s[8:11], s[4:5], 0x0 (entry 0)
        0xF408_0302, 0xFA00_0020,     // s_load_dwordx4 s[12:15], s[4:5], 0x20 (entry 1)
        vop2("v_mul_u32_u24", 6, int(7), 0), // v6 = thread id * 7 (a slot of some other wave)
        vop2("v_and_b32", 6, 255, 6), 0x3FF, //   mod 1024
        vop2("v_mul_u32_u24", 8, int(13), 0), // v8 = (thread id * 13 + 5) mod 1024 (its partner)
        vop2("v_add_nc_u32", 8, int(5), 8),
        vop2("v_and_b32", 8, 255, 8), 0x3FF,
        vop1("v_mov_b32", 3, int(0)), // v[3:5] = 0 (the stores' other channels)
        vop1("v_mov_b32", 4, int(0)),
        vop1("v_mov_b32", 5, int(0)),
        0xBF8C_C07F,                  // s_waitcnt lgkmcnt(0)
    ];
    words.extend(mubuf(0, 7, 6, 8)); // buffer_load_format_x v7, v6, s[8:11], 0 idxen (lines of every wave, 0 yet)
    words.extend([0xBF8C_0070, 0xBF8A_0000]); // s_waitcnt vmcnt(0) & lgkmcnt(0); s_barrier
    words.push(vop2("v_add_nc_u32", 2, int(1), 0)); // v2 = thread id + 1
    words.extend(mubuf(7, 2, 0, 8)); // buffer_store_format_xyzw v[2:5], v0, s[8:11], 0 idxen
    words.extend([0xBBFD_0000, 0xBF8A_0000]); // s_waitcnt_vscnt null, 0; s_barrier
    words.extend(mubuf(0, 1, 8, 8)); // buffer_load_format_x v1, v8, s[8:11], 0 idxen (the partner's write)
    words.push(0xBF8C_3F70); // s_waitcnt vmcnt(0)
    words.push(vop2("v_add_nc_u32", 2, t::vr(7), 1)); // v2 = the partner's value, plus the 0 read first (kept)
    words.extend(mubuf(7, 2, 0, 12)); // buffer_store_format_xyzw v[2:5], v0, s[12:15], 0 idxen
    words.push(endpgm());
    let table = |at| crate::UsedResource { kind: crate::ResourceType::Uav, root: crate::RootType::Table, table_offset_dwords: at, lower_bound: 0, stride: 4, dwords: 4, user_data: 4, slot: 1 };
    crate::native::NativeProgram {
        stage: HwStage::Cs,
        wave64: false,
        vgprs: 8,
        layout: vec![crate::RootParam { root: crate::RootType::Table, table_offset_dwords: 0, sgprs: 1, base_register: 0, user_data: 4, slot: 1 }],
        used: vec![table(0), table(8)],
        io: StageIo::Cs(ComputeIo { rsrc2: 5 << 1, threads: [1024, 1, 1] }),
        code: t::bytes_of(&words),
    }
}
