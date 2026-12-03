//! How fast the card reads and writes a buffer by where the buffer's memory lives: the card's
//! own memory (not seen by the processor, and seen through the BAR), the driver's system memory
//! (write-combined and cached), a memory file's pages imported as a dma-buf (`import_memfd`,
//! the route the game's memory takes), and anonymous processor pages imported by pointer
//! (`import_host`). One compute program, four kinds of access (dependent random loads,
//! sequential loads, stores, atomic adds), 1, 256 and 65,536 invocations; the card's own clock
//! (timestamps around the dispatch), the median of several runs after a warm-up.
//!
//! A measurement of this machine's card and driver, not a test of this crate: it runs only when
//! asked, on the card `ONYX_VK_CARD` names (unset here: "6950", the RX 6950 XT), and needs
//! `glslc` or `glslangValidator` on the path to build its program:
//!
//! `ONYX_VK_CARD=6950 cargo test -p vk --offline --lib memory_speed -- --ignored --nocapture`
//!
//! `ONYX_PROBE_MIB=<n>` changes the buffer's size (64 MiB by default; the RX 6950 XT's
//! Infinity Cache holds 128 MiB, so its own memory is measured mostly through that cache).

use super::*;
use std::process::Command;

extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
    fn memfd_create(name: *const u8, flags: u32) -> i32;
    fn ftruncate(fd: i32, len: i64) -> i32;
    fn close(fd: i32) -> i32;
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    fn madvise(addr: *mut c_void, len: usize, advice: i32) -> i32;
}
const MADV_NOHUGEPAGE: i32 = 15;
const RW: i32 = 3;
const MAP_PRIVATE: i32 = 2;
const MAP_ANONYMOUS: i32 = 0x20;
const FAILED: *mut c_void = usize::MAX as *mut c_void;
const MFD_CLOEXEC: u32 = 1;
const MFD_ALLOW_SEALING: u32 = 2;
const F_ADD_SEALS: i32 = 1033;
const F_SEAL_SHRINK: i32 = 2;

/// The program: `VARIANT` picks the access; `iters` turns of the loop per invocation over the
/// buffer's `mask + 1` words. Random loads follow a full-period congruential walk whose next
/// index adds the word just read (each load waits for the one before). Sequential loads,
/// stores and atomics touch word `i * count + gid`: a wave's lanes take neighbouring words.
const GLSL: &str = r#"#version 450
layout(local_size_x = 64) in;
layout(constant_id = 0) const uint VARIANT = 0u;
layout(std430, set = 0, binding = 0) buffer Data { uint data[]; };
layout(push_constant) uniform P { uint count; uint iters; uint mask; uint pad; };
void main() {
    uint gid = gl_GlobalInvocationID.x;
    if (gid >= count) return;
    uint acc = 0u;
    if (VARIANT == 0u) {
        uint idx = (gid * 2654435761u) & mask;
        for (uint i = 0u; i < iters; i++) {
            uint v = data[idx];
            acc += v;
            idx = (idx * 1664525u + 1013904223u + v) & mask;
        }
    } else if (VARIANT == 1u) {
        for (uint i = 0u; i < iters; i++) acc += data[(i * count + gid) & mask];
    } else if (VARIANT == 2u) {
        for (uint i = 0u; i < iters; i++) data[(i * count + gid) & mask] = i ^ gid;
    } else {
        for (uint i = 0u; i < iters; i++) atomicAdd(data[(i * count + gid) & mask], 1u);
    }
    if (acc == 0xdeadbeefu) data[gid & mask] = acc;
}
"#;

const VARIANTS: [&str; 4] = ["random loads", "seq loads", "stores", "atomic adds"];
const COUNTS: [u32; 3] = [1, 256, 65_536];
const WARM: usize = 2;
const RUNS: usize = 7;
/// What a dispatch on the card's own memory is sized to take (its loop count is found so).
const TARGET_NS: f64 = 4e6;
/// A dispatch on another home longer than this is cut (fewer turns), to stay far from the
/// kernel's time limit on a job.
const LONG_NS: f64 = 60e6;

fn spirv() -> Vec<u32> {
    let dir = std::env::temp_dir().join(format!("onyx-memory-speed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (src, out) = (dir.join("probe.comp"), dir.join("probe.spv"));
    std::fs::write(&src, GLSL).unwrap();
    let ran = |c: &mut Command| c.status().map(|s| s.success()).unwrap_or(false);
    let ok = ran(Command::new("glslc").args(["--target-env=vulkan1.3", "-O", "-fshader-stage=compute"]).arg(&src).arg("-o").arg(&out))
        || ran(Command::new("glslangValidator").args(["-V", "--target-env", "vulkan1.3", "-S", "comp"]).arg(&src).arg("-o").arg(&out));
    assert!(ok, "neither glslc nor glslangValidator built the probe's program");
    let bytes = std::fs::read(&out).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    bytes.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect()
}

/// A buffer of the probe's size in one home, with its descriptor set; what to give back.
struct Home {
    name: &'static str,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    ty: u32,
    size: u64,
    set: vk::DescriptorSet,
    fd: i32,
    host: *mut c_void,
}

struct Probe<'a> {
    card: &'a Card,
    layout: vk::PipelineLayout,
    pipelines: Vec<vk::Pipeline>,
    cb: vk::CommandBuffer,
    queries: vk::QueryPool,
    fence: vk::Fence,
    period: f64,
    valid: u64,
    mask: u32,
}

impl Probe<'_> {
    /// One dispatch, timed by the card: nanoseconds.
    fn once(&self, home: &Home, variant: usize, count: u32, iters: u32) -> f64 {
        let d = &self.card.device;
        let cb = self.cb;
        unsafe {
            d.reset_command_buffer(cb, vk::CommandBufferResetFlags::empty()).unwrap();
            d.begin_command_buffer(cb, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT)).unwrap();
            d.cmd_reset_query_pool(cb, self.queries, 0, 2);
            d.cmd_bind_pipeline(cb, vk::PipelineBindPoint::COMPUTE, self.pipelines[variant]);
            d.cmd_bind_descriptor_sets(cb, vk::PipelineBindPoint::COMPUTE, self.layout, 0, &[home.set], &[]);
            let pc = [count, iters, self.mask, 0];
            d.cmd_push_constants(cb, self.layout, vk::ShaderStageFlags::COMPUTE, 0, std::slice::from_raw_parts(pc.as_ptr() as *const u8, 16));
            d.cmd_write_timestamp(cb, vk::PipelineStageFlags::TOP_OF_PIPE, self.queries, 0);
            d.cmd_dispatch(cb, count.div_ceil(64), 1, 1);
            d.cmd_write_timestamp(cb, vk::PipelineStageFlags::BOTTOM_OF_PIPE, self.queries, 1);
            d.end_command_buffer(cb).unwrap();
            self.card.submit(&[cb], &[], &[], self.fence).unwrap();
            d.wait_for_fences(&[self.fence], true, 60_000_000_000).unwrap();
            d.reset_fences(&[self.fence]).unwrap();
            let mut t = [0u64; 2];
            d.get_query_pool_results(self.queries, 0, &mut t, vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT).unwrap();
            (t[1].wrapping_sub(t[0]) & self.valid) as f64 * self.period
        }
    }

    /// The buffer zeroed, `WARM` dispatches, then the median of `RUNS`: nanoseconds.
    fn median(&self, home: &Home, variant: usize, count: u32, iters: u32) -> f64 {
        let d = &self.card.device;
        self.card.run(|list| unsafe { d.cmd_fill_buffer(list, home.buffer, 0, vk::WHOLE_SIZE, 0) }).unwrap();
        for _ in 0..WARM {
            self.once(home, variant, count, iters);
        }
        let mut t: Vec<f64> = (0..RUNS).map(|_| self.once(home, variant, count, iters)).collect();
        t.sort_by(|a, b| a.partial_cmp(b).unwrap());
        t[RUNS / 2]
    }
}

fn describe(card: &Card, ty: u32) -> String {
    let t = card.memory.memory_types[ty as usize];
    let h = card.memory.memory_heaps[t.heap_index as usize];
    format!("type {ty} {:?}, heap {} ({} MiB, {:?})", t.property_flags, t.heap_index, h.size >> 20, h.flags)
}

/// A buffer of `size` bytes bound to `memory`, with a descriptor set over it.
unsafe fn home(card: &Card, pool: vk::DescriptorPool, set_layout: vk::DescriptorSetLayout, name: &'static str, memory: vk::DeviceMemory, ty: u32, size: u64, import: Import, fd: i32, host: *mut c_void) -> Res<Home> {
    let d = &card.device;
    let (buffer, need) = card.buffer(size, import)?;
    if need.memory_type_bits & (1 << ty) == 0 || need.size > size {
        return Err(format!("a buffer of {size:#x} bytes cannot live in type {ty} ({need:?})"));
    }
    unsafe {
        said("bind", d.bind_buffer_memory(buffer, memory, 0))?;
        let set = said("a set", d.allocate_descriptor_sets(&vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&[set_layout])))?[0];
        let info = [vk::DescriptorBufferInfo { buffer, offset: 0, range: vk::WHOLE_SIZE }];
        d.update_descriptor_sets(&[vk::WriteDescriptorSet::default().dst_set(set).dst_binding(0).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&info)], &[]);
        Ok(Home { name, buffer, memory, ty, size, set, fd, host })
    }
}

#[test]
#[ignore = "a measurement of the card and driver: ONYX_VK_CARD=6950 cargo test -p vk --offline --lib memory_speed -- --ignored --nocapture"]
fn memory_speed_by_where_the_buffer_lives() {
    let want = std::env::var("ONYX_VK_CARD").unwrap_or_else(|_| "6950".into());
    let card = Card::open_named(Some(&want)).unwrap();
    let d = &card.device;
    let size: u64 = std::env::var("ONYX_PROBE_MIB").ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(64) << 20;
    assert!(size.is_power_of_two(), "the probe's size is a power of two (its index mask)");
    let valid_bits = unsafe { card.instance.get_physical_device_queue_family_properties(card.physical) }[card.family as usize].timestamp_valid_bits;
    assert!(valid_bits > 0, "{}: the queue has no timestamps", card.name());
    let props = unsafe { card.instance.get_physical_device_properties(card.physical) };
    println!("memory_speed: on {} (ONYX_VK_CARD={want}, device id {:#x}, driver version {:#x}); buffer {} MiB; timestamp period {} ns, {valid_bits} bits", card.name(), props.device_id, props.driver_version, size >> 20, card.facts().timestamp_period);

    let words = spirv();
    unsafe {
        let module = d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words), None).unwrap();
        let binding = [vk::DescriptorSetLayoutBinding::default().binding(0).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).descriptor_count(1).stage_flags(vk::ShaderStageFlags::COMPUTE)];
        let set_layout = d.create_descriptor_set_layout(&vk::DescriptorSetLayoutCreateInfo::default().bindings(&binding), None).unwrap();
        let range = [vk::PushConstantRange { stage_flags: vk::ShaderStageFlags::COMPUTE, offset: 0, size: 16 }];
        let layout = d.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&[set_layout]).push_constant_ranges(&range), None).unwrap();
        let pipelines: Vec<vk::Pipeline> = (0..VARIANTS.len() as u32)
            .map(|v| {
                let entry = [vk::SpecializationMapEntry { constant_id: 0, offset: 0, size: 4 }];
                let data = v.to_le_bytes();
                let spec = vk::SpecializationInfo::default().map_entries(&entry).data(&data);
                let stage = vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::COMPUTE).module(module).name(c"main").specialization_info(&spec);
                d.create_compute_pipelines(vk::PipelineCache::null(), &[vk::ComputePipelineCreateInfo::default().stage(stage).layout(layout)], None).unwrap()[0]
            })
            .collect();
        let sizes = [vk::DescriptorPoolSize { ty: vk::DescriptorType::STORAGE_BUFFER, descriptor_count: 8 }];
        let pool = d.create_descriptor_pool(&vk::DescriptorPoolCreateInfo::default().max_sets(8).pool_sizes(&sizes), None).unwrap();
        let cpool = d.create_command_pool(&vk::CommandPoolCreateInfo::default().queue_family_index(card.family).flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER), None).unwrap();
        let cb = d.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(cpool).level(vk::CommandBufferLevel::PRIMARY).command_buffer_count(1)).unwrap()[0];
        let queries = d.create_query_pool(&vk::QueryPoolCreateInfo::default().query_type(vk::QueryType::TIMESTAMP).query_count(2), None).unwrap();
        let fence = d.create_fence(&vk::FenceCreateInfo::default(), None).unwrap();
        let valid = if valid_bits >= 64 { u64::MAX } else { (1u64 << valid_bits) - 1 };
        let probe = Probe { card: &card, layout, pipelines, cb, queries, fence, period: card.facts().timestamp_period as f64, valid, mask: (size / 4 - 1) as u32 };

        // The homes, each made or its refusal said.
        let mut homes: Vec<Home> = Vec::new();
        let mut missing: Vec<(&str, String)> = Vec::new();
        for (name, place) in [("vram", Place::Card), ("vram+bar", Place::CardWritable), ("gtt wc", Place::System), ("gtt cached", Place::SystemCached)] {
            let Some(ty) = card.memory_type_for(place) else {
                missing.push((name, "no such memory type".into()));
                continue;
            };
            if name != "vram" && homes.iter().any(|h| h.ty == ty) {
                missing.push((name, format!("same type {ty} as another home")));
                continue;
            }
            let (_, need) = card.buffer(size, Import::No).map(|(b, n)| (card.destroy_buffer(b), n)).unwrap();
            let m = card.allocate_type(ty, need.size).unwrap();
            homes.push(home(&card, pool, set_layout, name, m, ty, need.size, Import::No, -1, std::ptr::null_mut()).unwrap());
        }
        // A memory file's pages through udmabuf, as the runtime gives the game's memory.
        let fd = memfd_create(c"memory-speed".as_ptr() as _, MFD_CLOEXEC | MFD_ALLOW_SEALING);
        assert!(fd >= 0 && ftruncate(fd, size as i64) == 0 && fcntl(fd, F_ADD_SEALS, F_SEAL_SHRINK) == 0);
        match card.import_memfd(fd, 0, size) {
            Ok((m, ty)) => homes.push(home(&card, pool, set_layout, "memfd", m, ty, size, Import::DmaBuf, fd, std::ptr::null_mut()).unwrap()),
            Err(e) => {
                missing.push(("memfd", e));
                close(fd);
            }
        }
        // Anonymous processor pages by pointer (VK_EXT_external_memory_host).
        match card.host_import_alignment() {
            None => missing.push(("host ptr", "the card has no VK_EXT_external_memory_host".into())),
            Some(line) => {
                let at = mmap(std::ptr::null_mut(), size as usize, RW, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
                assert!(at != FAILED && at as u64 % line == 0 && size % line == 0);
                // ONYX_PROBE_HOST_SMALL_PAGES=1: the pages kept at 4 KiB (MADV_NOHUGEPAGE), as a
                // memory file's are while the system gives shared memory no huge pages.
                if std::env::var("ONYX_PROBE_HOST_SMALL_PAGES").as_deref() == Ok("1") {
                    assert_eq!(madvise(at, size as usize, MADV_NOHUGEPAGE), 0);
                    println!("  host ptr: MADV_NOHUGEPAGE");
                }
                std::ptr::write_bytes(at as *mut u8, 0, size as usize);
                match card.import_host(at, size) {
                    Ok((m, ty)) => homes.push(home(&card, pool, set_layout, "host ptr", m, ty, size, Import::Host, -1, at).unwrap()),
                    Err(e) => {
                        missing.push(("host ptr", e));
                        munmap(at, size as usize);
                    }
                }
            }
        }
        for h in &homes {
            println!("  {:<10} {}", h.name, describe(&card, h.ty));
        }
        for (n, why) in &missing {
            println!("  {n:<10} not measured: {why}");
        }
        assert_eq!(homes[0].name, "vram", "the card's own memory is the reference");

        // The table: per row, the loop count is found on the card's own memory, then each home is
        // measured with it (cut on a home where it would run too long).
        let mut rows: Vec<(String, u32, Vec<(f64, u32)>)> = Vec::new();
        for (v, vname) in VARIANTS.iter().enumerate() {
            for &count in &COUNTS {
                let mut iters = 64u32;
                for _ in 0..4 {
                    probe.once(&homes[0], v, count, iters);
                    let t = probe.once(&homes[0], v, count, iters);
                    let want = ((iters as f64) * TARGET_NS / t.max(1.0)).clamp(16.0, (1u32 << 24) as f64) as u32;
                    if want <= iters * 2 && want >= iters / 2 {
                        iters = want;
                        break;
                    }
                    iters = want;
                }
                let mut cells = Vec::new();
                for h in &homes {
                    let mut n = iters;
                    let t = probe.once(h, v, count, n);
                    if t > LONG_NS {
                        n = ((n as f64) * (LONG_NS / 3.0) / t).max(4.0) as u32;
                    }
                    let ns = probe.median(h, v, count, n);
                    cells.push((ns / (n as f64 * count as f64), n));
                }
                let label = format!("{vname} x{count}");
                println!("  measured {label:<22} iters {iters:>8}: {}", cells.iter().map(|c| format!("{:.3}", c.0)).collect::<Vec<_>>().join(" "));
                rows.push((label, iters, cells));
            }
        }

        println!("\nmemory_speed on {}: median GPU ns per loop turn per invocation (dispatch time / (turns x invocations)); {} runs after {} warm-up", card.name(), RUNS, WARM);
        print!("{:<22} {:>8}", "access x invocations", "turns");
        for h in &homes {
            print!(" {:>11}", h.name);
        }
        println!();
        for (label, iters, cells) in &rows {
            print!("{label:<22} {iters:>8}");
            for (ns, n) in cells {
                let mark = if n != iters { "*" } else { " " };
                print!(" {:>10.3}{mark}", ns);
            }
            println!();
        }
        println!("(* fewer turns on that home, its dispatch being long)\n\nratio to vram:");
        for (label, _, cells) in &rows {
            print!("{label:<22} {:>8}", "");
            for (ns, _) in cells {
                print!(" {:>10.2}x", ns / cells[0].0);
            }
            println!();
        }

        // Cells more than 1.5x away from the card's own memory, measured again with it.
        println!("\nconfirmations (vram, then the home, measured again):");
        for (r, (label, _, cells)) in rows.iter().enumerate() {
            let (v, count) = (r / COUNTS.len(), COUNTS[r % COUNTS.len()]);
            for (i, (ns, n)) in cells.iter().enumerate().skip(1) {
                let ratio = ns / cells[0].0;
                if !(1.0 / 1.5..=1.5).contains(&ratio) {
                    let a = probe.median(&homes[0], v, count, cells[0].1) / (cells[0].1 as f64 * count as f64);
                    let b = probe.median(&homes[i], v, count, *n) / (*n as f64 * count as f64);
                    println!("  {label:<22} {:<10} first {ratio:>7.2}x; again: vram {a:.3} ns, {} {b:.3} ns, {:.2}x", homes[i].name, homes[i].name, b / a);
                }
            }
        }

        for h in homes {
            d.destroy_buffer(h.buffer, None);
            card.free(h.memory, h.ty, h.size);
            if h.fd >= 0 {
                close(h.fd);
            }
            if !h.host.is_null() {
                munmap(h.host, h.size as usize);
            }
        }
        d.destroy_fence(fence, None);
        d.destroy_query_pool(queries, None);
        d.destroy_command_pool(cpool, None);
        d.destroy_descriptor_pool(pool, None);
        for p in probe.pipelines {
            d.destroy_pipeline(p, None);
        }
        d.destroy_pipeline_layout(layout, None);
        d.destroy_descriptor_set_layout(set_layout, None);
        d.destroy_shader_module(module, None);
    }
}
