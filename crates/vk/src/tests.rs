use super::*;

#[test]
fn the_card_is_chosen_by_name_or_by_its_own_memory() {
    let cards = [("llvmpipe".to_string(), false, 0), ("Small Card".to_string(), true, 4 << 30), ("Big Card".to_string(), true, 16 << 30)];
    assert_eq!(choose(&cards, None), Some(2), "the discrete card with the most memory");
    assert_eq!(choose(&cards, Some("small")), Some(1), "by a part of its name, case aside");
    assert_eq!(choose(&cards, Some("llvm")), Some(0));
    assert_eq!(choose(&cards, Some("none such")), None);
    assert_eq!(choose(&cards[..1], None), Some(0), "a software renderer when it is all there is");
    assert_eq!(choose(&[], None), None);
}

#[test]
fn a_present_mode_is_taken_as_the_sync_interval_asks_or_as_chosen_by_name_and_refused_by_name() {
    use vk::PresentModeKHR as M;
    let all = [M::FIFO, M::FIFO_RELAXED, M::MAILBOX, M::IMMEDIATE];
    // As the sync interval asks: FIFO to wait for the refresh; else IMMEDIATE, MAILBOX, FIFO in turn.
    assert_eq!(Pacing::Interval { wait: true }.mode(&all), Ok(M::FIFO));
    assert_eq!(Pacing::Interval { wait: false }.mode(&all), Ok(M::IMMEDIATE));
    assert_eq!(Pacing::Interval { wait: false }.mode(&[M::FIFO, M::MAILBOX]), Ok(M::MAILBOX));
    assert_eq!(Pacing::Interval { wait: false }.mode(&[M::FIFO]), Ok(M::FIFO));
    // Chosen: exactly that mode, whatever the interval would take, or refused naming both sides.
    assert_eq!(Pacing::Chosen(M::MAILBOX).mode(&all), Ok(M::MAILBOX));
    assert_eq!(Pacing::Chosen(M::FIFO_RELAXED).mode(&all), Ok(M::FIFO_RELAXED));
    assert_eq!(Pacing::Chosen(M::IMMEDIATE).mode(&[M::FIFO, M::MAILBOX]), Err("vk: the surface does not offer the present mode immediate (it offers fifo, mailbox)".to_string()));
    // Names, both ways; a name that is none is refused with the list of those that are.
    assert_eq!(["immediate", "mailbox", "fifo", "fifo-relaxed"].map(|n| mode_named(n).unwrap()), [M::IMMEDIATE, M::MAILBOX, M::FIFO, M::FIFO_RELAXED]);
    assert_eq!(mode_named("vsync"), Err("vk: no present mode is named \"vsync\" (the names are immediate, mailbox, fifo, fifo-relaxed)".to_string()));
    assert_eq!(mode_named("Immediate").is_err(), true, "names are Vulkan's, in lower case");
    assert_eq!((mode_name(M::FIFO_RELAXED), mode_name(M::SHARED_DEMAND_REFRESH)), ("fifo-relaxed".to_string(), "SHARED_DEMAND_REFRESH".to_string()));
}

#[test]
fn a_device_fault_report_is_said_in_words() {
    let at = |t, a, p| vk::DeviceFaultAddressInfoEXT { address_type: t, reported_address: a, address_precision: p };
    let mut v = vk::DeviceFaultVendorInfoEXT { vendor_fault_code: 0x31, vendor_fault_data: 0x4, ..Default::default() };
    v.description[..4].copy_from_slice(&[b'u' as i8, b't' as i8, b'c' as i8, b'l' as i8]);
    assert_eq!(fault_said("", &[], &[]), "no description");
    assert_eq!(
        fault_said("page fault", &[at(vk::DeviceFaultAddressTypeEXT::READ_INVALID, 0x1234_5678, 0x1000), at(vk::DeviceFaultAddressTypeEXT::INSTRUCTION_POINTER_FAULT, 0x8000_0040, 1)], &[v]),
        "page fault; a read of an invalid address at 0x12345678 (in 0x12345000..0x12346000); an instruction pointer (fault) at 0x80000040 (in 0x80000040..0x80000041); vendor fault 0x31 data 0x4 (utcl)"
    );
}

fn buffer(card: &Card, size: u64, usage: vk::BufferUsageFlags) -> (vk::Buffer, vk::MemoryRequirements) {
    let b = unsafe { card.device.create_buffer(&vk::BufferCreateInfo::default().size(size).usage(usage), None) }.unwrap();
    (b, unsafe { card.device.get_buffer_memory_requirements(b) })
}

const SEEN_BY_PROCESSOR: vk::MemoryPropertyFlags = vk::MemoryPropertyFlags::from_raw(vk::MemoryPropertyFlags::HOST_VISIBLE.as_raw() | vk::MemoryPropertyFlags::HOST_COHERENT.as_raw());

/// The card clears a picture and the processor reads it back: the device, its queue, its
/// memory and a wait all work, with no program involved.
#[test]
fn a_cleared_picture_comes_back_to_the_processor() {
    let card = Card::open().unwrap();
    let d = &card.device;
    let (w, h) = (64u32, 64u32);
    unsafe {
        let image = d.create_image(&vk::ImageCreateInfo::default().image_type(vk::ImageType::TYPE_2D).format(vk::Format::R8G8B8A8_UNORM).extent(vk::Extent3D { width: w, height: h, depth: 1 })
            .mip_levels(1).array_layers(1).samples(vk::SampleCountFlags::TYPE_1).usage(vk::ImageUsageFlags::TRANSFER_SRC | vk::ImageUsageFlags::TRANSFER_DST), None).unwrap();
        let ir = d.get_image_memory_requirements(image);
        let im = card.allocate(ir, ir.size, vk::MemoryPropertyFlags::DEVICE_LOCAL).unwrap();
        d.bind_image_memory(image, im, 0).unwrap();
        let (back, br) = buffer(&card, (w * h * 4) as u64, vk::BufferUsageFlags::TRANSFER_DST);
        let bm = card.allocate(br, br.size, SEEN_BY_PROCESSOR).unwrap();
        d.bind_buffer_memory(back, bm, 0).unwrap();
        let whole = vk::ImageSubresourceRange { aspect_mask: vk::ImageAspectFlags::COLOR, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: 1 };
        let moved = |from, to, src, dst| vk::ImageMemoryBarrier::default().old_layout(from).new_layout(to).src_access_mask(src).dst_access_mask(dst)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED).dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED).image(image).subresource_range(whole);
        card.run(|list| {
            d.cmd_pipeline_barrier(list, vk::PipelineStageFlags::TOP_OF_PIPE, vk::PipelineStageFlags::TRANSFER, vk::DependencyFlags::empty(), &[], &[],
                &[moved(vk::ImageLayout::UNDEFINED, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::AccessFlags::empty(), vk::AccessFlags::TRANSFER_WRITE)]);
            d.cmd_clear_color_image(list, image, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &vk::ClearColorValue { float32: [1.0, 0.5, 0.0, 1.0] }, &[whole]);
            d.cmd_pipeline_barrier(list, vk::PipelineStageFlags::TRANSFER, vk::PipelineStageFlags::TRANSFER, vk::DependencyFlags::empty(), &[], &[],
                &[moved(vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::AccessFlags::TRANSFER_WRITE, vk::AccessFlags::TRANSFER_READ)]);
            let part = vk::BufferImageCopy::default().image_subresource(vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::COLOR, mip_level: 0, base_array_layer: 0, layer_count: 1 })
                .image_extent(vk::Extent3D { width: w, height: h, depth: 1 });
            d.cmd_copy_image_to_buffer(list, image, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, back, &[part]);
        })
        .unwrap();
        let p = d.map_memory(bm, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty()).unwrap() as *const u8;
        let px = std::slice::from_raw_parts(p, (w * h * 4) as usize);
        assert_eq!(&px[..4], &[255, 128, 0, 255], "the first pixel on {}", card.name());
        assert_eq!(&px[px.len() - 4..], &[255, 128, 0, 255], "the last pixel");
        d.unmap_memory(bm);
        d.destroy_buffer(back, None);
        d.destroy_image(image, None);
        d.free_memory(bm, None);
        d.free_memory(im, None);
    }
}

#[cfg(target_os = "linux")]
mod placed {
    use super::*;
    extern "C" {
        fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut c_void;
        fn munmap(addr: *mut c_void, len: usize) -> i32;
    }
    const PROT_NONE: i32 = 0;
    const MAP_PRIVATE: i32 = 2;
    const MAP_ANONYMOUS: i32 = 0x20;
    const MAP_NORESERVE: i32 = 0x4000;
    const MAP_FIXED_NOREPLACE: i32 = 0x10_0000;

    /// The memory model's premise, on Linux: the card's memory sits at an address we choose (one
    /// in the window the game's pools live in, between 4 GiB and 2^37), the processor writes
    /// through that address, and the card reads those bytes with no copy between.
    #[test]
    fn the_cards_memory_sits_at_a_chosen_address_and_the_card_reads_what_is_written_there() {
        let card = Card::open().unwrap();
        let Some(line) = card.placed_alignment() else {
            eprintln!("skipped: {} cannot place a mapping", card.name());
            return;
        };
        let size = (4u64 << 20).next_multiple_of(line);
        let want = 0x1f_7680_0000usize as *mut c_void;
        let d = &card.device;
        unsafe {
            let held = mmap(want, size as usize, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE | MAP_FIXED_NOREPLACE, -1, 0);
            assert_eq!(held, want, "the address range is free and ours");
            let (game, gr) = buffer(&card, size, vk::BufferUsageFlags::TRANSFER_SRC);
            let gm = card.allocate(gr, size, SEEN_BY_PROCESSOR).unwrap();
            d.bind_buffer_memory(game, gm, 0).unwrap();
            card.map_at(gm, size, want).unwrap();
            // The processor writes at the chosen address, as the game writes at its pool's.
            let bytes = std::slice::from_raw_parts_mut(want as *mut u8, size as usize);
            for (i, b) in bytes.iter_mut().enumerate() {
                *b = (i * 31 + i / 4096) as u8;
            }
            let (back, br) = buffer(&card, size, vk::BufferUsageFlags::TRANSFER_DST);
            let bm = card.allocate(br, br.size, SEEN_BY_PROCESSOR).unwrap();
            d.bind_buffer_memory(back, bm, 0).unwrap();
            card.run(|list| d.cmd_copy_buffer(list, game, back, &[vk::BufferCopy { src_offset: 0, dst_offset: 0, size }])).unwrap();
            let p = d.map_memory(bm, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty()).unwrap() as *const u8;
            let read = std::slice::from_raw_parts(p, size as usize);
            assert!(read == &*bytes, "the card read the bytes written at {want:p} on {}", card.name());
            // Off the card's line, the mapping is refused by us, with its reason.
            assert!(card.map_at(gm, size, (want as usize + 1) as *mut c_void).is_err());
            d.unmap_memory(bm);
            d.destroy_buffer(back, None);
            d.destroy_buffer(game, None);
            d.free_memory(bm, None);
            d.free_memory(gm, None);
            munmap(want, size as usize);
        }
    }
}

/// What the card says of itself is read at its opening, and its heaps' budget and use are told.
#[test]
fn the_card_is_described_and_its_heaps_are_measured() {
    let card = Card::open().unwrap();
    let f = card.facts();
    assert!(!card.name().is_empty() && f.vendor_id != 0 && f.api_version >= vk::API_VERSION_1_1, "{f:?}");
    assert!(!(f.discrete && f.software), "a card is not both its own and the processor's");
    let heaps = card.budget();
    assert!(!heaps.is_empty() && heaps.iter().all(|h| h.size > 0 && h.budget > 0), "{heaps:?}");
    assert!(heaps.iter().any(|h| h.device_local), "a card has memory it calls its own: {heaps:?}");
    eprintln!("{}: vendor {:#x} device {:#x}, Vulkan {}.{}, heaps {heaps:?}", card.name(), f.vendor_id, f.device_id, vk::api_version_major(f.api_version), vk::api_version_minor(f.api_version));
}

/// Each kind of memory is a type of the kind asked, or the card has none of it.
#[test]
fn memory_is_found_by_who_reaches_it() {
    let card = Card::open().unwrap();
    let own = card.memory_type_for(Place::Card).expect("a card has memory of its own");
    assert!(card.type_is(own).0);
    for place in [Place::System, Place::SystemCached] {
        let t = card.memory_type_for(place).expect("memory the processor writes");
        assert!(card.type_is(t).1, "{place:?} is memory the processor reaches");
    }
    match card.memory_type_for(Place::CardWritable) {
        Some(t) => assert_eq!(card.type_is(t), (true, true)),
        None => eprintln!("{}: none of its own memory is the processor's to write", card.name()),
    }
}

/// A buffer of ours in memory of a type asked for: bound, addressed, written by the processor
/// through a mapping the driver places, read by the card; and the memory is counted while held.
#[test]
fn a_buffer_in_memory_of_a_kind_is_written_by_the_processor_and_read_by_the_card() {
    let card = Card::open().unwrap();
    let d = &card.device;
    let size = 1u64 << 20;
    let ty = card.memory_type_for(Place::System).unwrap();
    let (from, need) = card.buffer(size, Import::No).unwrap();
    let (to, _) = card.buffer(size, Import::No).unwrap();
    assert!(need.memory_type_bits & (1 << ty) != 0 && need.size >= size);
    let (fm, tm) = (card.allocate_type(ty, need.size).unwrap(), card.allocate_type(ty, need.size).unwrap());
    unsafe {
        d.bind_buffer_memory(from, fm, 0).unwrap();
        d.bind_buffer_memory(to, tm, 0).unwrap();
        // A card address where the card gives them: two buffers, two addresses.
        let (fa, ta) = (card.address(from), card.address(to));
        assert_eq!(fa != 0, card.facts().buffer_device_address);
        assert!(fa == 0 || fa != ta);
        let p = card.map(fm).unwrap() as *mut u8;
        let bytes = std::slice::from_raw_parts_mut(p, size as usize);
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = (i * 7 + i / 251) as u8;
        }
        card.run(|list| d.cmd_copy_buffer(list, from, to, &[vk::BufferCopy { src_offset: 0, dst_offset: 0, size }])).unwrap();
        let q = card.map(tm).unwrap() as *const u8;
        assert!(std::slice::from_raw_parts(q, size as usize) == &*bytes, "the card read what was written on {}", card.name());
        // Zeroed by the card: every byte the processor wrote reads 0 afterwards.
        card.zero(fm, need.size).unwrap();
        assert!(bytes.iter().all(|&b| b == 0), "the memory reads zero after the card's fill");
        card.unmap(fm);
        card.unmap(tm);
        d.destroy_buffer(from, None);
        d.destroy_buffer(to, None);
        card.free(fm, ty, need.size);
        card.free(tm, ty, need.size);
    }
}

#[cfg(target_os = "linux")]
mod memory {
    use super::*;
    extern "C" {
        fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut c_void;
        fn munmap(addr: *mut c_void, len: usize) -> i32;
        fn memfd_create(name: *const u8, flags: u32) -> i32;
        fn ftruncate(fd: i32, len: i64) -> i32;
        fn close(fd: i32) -> i32;
    }
    const RW: i32 = 3;
    const MAP_SHARED: i32 = 1;
    const MAP_PRIVATE: i32 = 2;
    const MAP_ANONYMOUS: i32 = 0x20;
    const MAP_NORESERVE: i32 = 0x4000;
    const MAP_FIXED_NOREPLACE: i32 = 0x10_0000;
    const FAILED: *mut c_void = usize::MAX as *mut c_void;

    /// A placed mapping ended with its range kept: the range is still held (nothing else can
    /// be mapped there) until its holder lets it go.
    #[test]
    fn a_placed_mapping_ends_with_its_range_still_held() {
        let card = Card::open().unwrap();
        let Some(line) = card.placed_alignment() else {
            eprintln!("skipped: {} cannot place a mapping", card.name());
            assert!(card.unmap_reserving(vk::DeviceMemory::null()).is_err());
            return;
        };
        let size = (1u64 << 20).next_multiple_of(line);
        let want = 0x5600_1000_0000usize as *mut c_void;
        let ty = card.memory_type_for(Place::System).unwrap();
        unsafe {
            assert_eq!(mmap(want, size as usize, 0, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE | MAP_FIXED_NOREPLACE, -1, 0), want);
            let m = card.allocate_type(ty, size).unwrap();
            card.map_at(m, size, want).unwrap();
            *(want as *mut u64) = 0x1234;
            card.unmap_reserving(m).unwrap();
            assert_eq!(mmap(want, size as usize, 0, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE | MAP_FIXED_NOREPLACE, -1, 0), FAILED, "the range is still held after the mapping ended");
            card.free(m, ty, size);
            assert_eq!(munmap(want, size as usize), 0);
        }
    }

    /// `import_host` on `size` bytes at `at`, holding `pattern`: when the card takes them, a
    /// buffer over them is copied by the card and compared. Ok(()): taken and read; Err: the
    /// refusal's text.
    unsafe fn taken_and_read(card: &Card, at: *mut c_void, size: u64) -> Res<()> {
        let d = &card.device;
        unsafe {
            let bytes = std::slice::from_raw_parts_mut(at as *mut u8, size as usize);
            for (i, b) in bytes.iter_mut().enumerate() {
                *b = (i * 13 + i / 4096) as u8;
            }
            let (m, ty) = card.import_host(at, size)?;
            let (over, need) = card.buffer(size, Import::Host).unwrap();
            assert!(need.size <= size && need.memory_type_bits & (1 << ty) != 0);
            d.bind_buffer_memory(over, m, 0).unwrap();
            let (back, br) = card.buffer(size, Import::No).unwrap();
            let bt = card.memory_type_for(Place::System).unwrap();
            let bm = card.allocate_type(bt, br.size).unwrap();
            d.bind_buffer_memory(back, bm, 0).unwrap();
            card.run(|list| d.cmd_copy_buffer(list, over, back, &[vk::BufferCopy { src_offset: 0, dst_offset: 0, size }])).unwrap();
            let p = card.map(bm).unwrap() as *const u8;
            assert!(std::slice::from_raw_parts(p, size as usize) == &*bytes, "the card read the processor's own pages on {}", card.name());
            card.unmap(bm);
            d.destroy_buffer(over, None);
            d.destroy_buffer(back, None);
            card.free(bm, bt, br.size);
            card.free(m, ty, size);
            Ok(())
        }
    }

    /// The processor's own memory given to the card (VK_EXT_external_memory_host): anonymous
    /// pages are taken and read by the card, or refused with the driver's code; pages of a
    /// shared file are the driver's to take or refuse (this machine's Radeon driver refuses
    /// them), and either way the answer is the driver's own, said as it is.
    #[test]
    fn the_processors_own_memory_is_taken_by_the_card_or_refused_with_the_drivers_word() {
        let card = Card::open().unwrap();
        let Some(line) = card.host_import_alignment() else {
            eprintln!("{} takes no processor memory", card.name());
            assert!(unsafe { card.import_host(0x5600_2000_0000usize as *mut c_void, 4096) }.is_err());
            return;
        };
        let size = (1usize << 20).next_multiple_of(line as usize);
        unsafe {
            let own = mmap(0x5600_2000_0000usize as *mut c_void, size, RW, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED_NOREPLACE, -1, 0);
            assert_eq!(own as usize, 0x5600_2000_0000);
            match taken_and_read(&card, own, size as u64) {
                Ok(()) => eprintln!("{}: anonymous processor memory taken and read by the card", card.name()),
                Err(e) => {
                    assert!(e.contains("refused") || e.contains("not the card's"), "{e}");
                    eprintln!("{}: anonymous processor memory refused: {e}", card.name());
                }
            }
            // Off the card's line: refused by us, with the reason.
            assert!(card.import_host((own as usize + 1) as *mut c_void, size as u64).unwrap_err().contains("line"));
            assert_eq!(munmap(own, size), 0);

            let fd = memfd_create(c"vk-test-shared".as_ptr() as _, 0);
            assert!(fd >= 0 && ftruncate(fd, size as i64) == 0);
            let shared = mmap(0x5600_3000_0000usize as *mut c_void, size, RW, MAP_SHARED | MAP_FIXED_NOREPLACE, fd, 0);
            assert_eq!(shared as usize, 0x5600_3000_0000);
            match taken_and_read(&card, shared, size as u64) {
                Ok(()) => eprintln!("{}: a shared file's pages taken and read by the card", card.name()),
                Err(e) => {
                    assert!(e.contains("refused") || e.contains("not the card's"), "{e}");
                    eprintln!("{}: a shared file's pages refused: {e}", card.name());
                }
            }
            assert_eq!((munmap(shared, size), close(fd)), (0, 0));
        }
    }

    extern "C" {
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }
    const MFD_CLOEXEC: u32 = 1;
    const MFD_ALLOW_SEALING: u32 = 2;
    const F_ADD_SEALS: i32 = 1033;
    const F_SEAL_SHRINK: i32 = 2;

    /// `size` bytes at `offset` of a memory file, mapped shared by the processor, given to the
    /// card as a dma-buf (udmabuf, then VK_EXT_external_memory_dma_buf). Half the bytes are
    /// written before the import and half after (pages the kernel pinned at the import must be
    /// the ones the processor's mapping then faults in); the card copies all of them out and
    /// they are compared; then the card fills a range of the imported buffer and the processor
    /// reads it through its own mapping, the bytes around it untouched. Ok(None): done;
    /// Ok(Some(why)): this card or system takes no dma-buf, said; Err: a fault.
    unsafe fn memory_file_round_trip(card: &Card, offset: u64, size: u64) -> Res<Option<String>> {
        let d = &card.device;
        if !card.takes_dmabuf() {
            return Ok(Some(format!("{} takes no dma-buf", card.name())));
        }
        unsafe {
            let fd = memfd_create(c"vk-test-udmabuf".as_ptr() as _, MFD_CLOEXEC | MFD_ALLOW_SEALING);
            assert!(fd >= 0 && ftruncate(fd, (offset + size) as i64) == 0);
            assert_eq!(fcntl(fd, F_ADD_SEALS, F_SEAL_SHRINK), 0);
            let whole = (offset + size) as usize;
            let map = mmap(std::ptr::null_mut(), whole, RW, MAP_SHARED, fd, 0);
            assert_ne!(map, FAILED);
            let bytes = std::slice::from_raw_parts_mut((map as *mut u8).add(offset as usize), size as usize);
            let pattern = |i: usize| (i * 29 + i / 4096 + 1) as u8;
            let half = size as usize / 2;
            for (i, b) in bytes[..half].iter_mut().enumerate() {
                *b = pattern(i);
            }
            let t = std::time::Instant::now();
            let (m, ty) = match card.import_memfd(fd, offset, size) {
                Ok(x) => x,
                Err(e) if e.contains("/dev/udmabuf cannot be opened") => {
                    assert_eq!((munmap(map, whole), close(fd)), (0, 0));
                    return Ok(Some(e));
                }
                Err(e) => {
                    assert_eq!((munmap(map, whole), close(fd)), (0, 0));
                    return Err(e);
                }
            };
            let took = t.elapsed();
            for (i, b) in bytes[half..].iter_mut().enumerate() {
                *b = pattern(half + i);
            }
            let (over, need) = card.buffer(size, Import::DmaBuf).unwrap();
            assert!(need.size <= size && need.memory_type_bits & (1 << ty) != 0, "{need:?}, type {ty}");
            d.bind_buffer_memory(over, m, 0).unwrap();
            let (back, br) = card.buffer(size, Import::No).unwrap();
            let bt = card.memory_type_for(Place::SystemCached).unwrap();
            let bm = card.allocate_type(bt, br.size).unwrap();
            d.bind_buffer_memory(back, bm, 0).unwrap();
            card.run(|list| d.cmd_copy_buffer(list, over, back, &[vk::BufferCopy { src_offset: 0, dst_offset: 0, size }])).unwrap();
            let p = card.map(bm).unwrap() as *const u8;
            let read = std::slice::from_raw_parts(p, size as usize);
            let first_wrong = read.iter().zip(bytes.iter()).position(|(a, b)| a != b);
            assert_eq!(first_wrong, None, "the card read the memory file's bytes as the processor wrote them, on {}", card.name());
            // The card writes: a fill of the middle quarter, seen through the processor's mapping.
            let (from, len) = (size / 4 & !3, size / 4 & !3);
            card.run(|list| d.cmd_fill_buffer(list, over, from, len, 0xa5c3_0f5a)).unwrap();
            let words = std::slice::from_raw_parts(bytes.as_ptr().add(from as usize) as *const u32, len as usize / 4);
            assert!(words.iter().all(|&w| w == 0xa5c3_0f5a), "the processor reads what the card wrote");
            assert_eq!((bytes[from as usize - 1], bytes[(from + len) as usize]), (pattern(from as usize - 1), pattern((from + len) as usize)), "and the bytes around it are as they were");
            card.unmap(bm);
            d.destroy_buffer(over, None);
            d.destroy_buffer(back, None);
            card.free(bm, bt, br.size);
            card.free(m, ty, size);
            eprintln!("{}: {} MiB of a memory file at offset {offset:#x} imported as a dma-buf (type {ty}) in {took:?}, read and written by the card", card.name(), size >> 20);
            assert_eq!((munmap(map, whole), close(fd)), (0, 0));
            Ok(None)
        }
    }

    /// A memory file's pages given to the card as a dma-buf: a few MiB at an offset into the
    /// file, read and written by the card and the processor alike; or, on a card or system that
    /// takes no dma-buf, that said.
    #[test]
    fn a_memory_files_pages_are_read_and_written_by_the_card_through_a_dmabuf() {
        let card = Card::open().unwrap();
        match unsafe { memory_file_round_trip(&card, 0x1_0000, 4 << 20) } {
            Ok(None) => {}
            Ok(Some(why)) => eprintln!("skipped: {why}"),
            Err(e) => panic!("{e}"),
        }
    }

    /// The same at 1 GiB: size is no limit on this route.
    #[test]
    fn a_gigabyte_of_a_memory_file_is_taken_by_the_card_through_a_dmabuf() {
        let card = Card::open().unwrap();
        match unsafe { memory_file_round_trip(&card, 0, 1 << 30) } {
            Ok(None) => {}
            Ok(Some(why)) => eprintln!("skipped: {why}"),
            Err(e) => panic!("{e}"),
        }
    }
}

/// A fence given to the queue with no work of its own is signalled only when the work given
/// before it is done: a long fill, then the fence, and when the fence is signalled the last
/// byte the fill wrote is there. And the queue takes submissions from several threads at once.
#[test]
fn a_fence_submitted_alone_follows_the_work_before_it() {
    let card = Card::open().unwrap();
    let d = &card.device;
    let size = 64u64 << 20;
    unsafe {
        let (b, needs) = buffer(&card, size, vk::BufferUsageFlags::TRANSFER_DST);
        let m = card.allocate(needs, needs.size, SEEN_BY_PROCESSOR).unwrap();
        d.bind_buffer_memory(b, m, 0).unwrap();
        let pool = d.create_command_pool(&vk::CommandPoolCreateInfo::default().queue_family_index(card.family), None).unwrap();
        let list = d.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(pool).level(vk::CommandBufferLevel::PRIMARY).command_buffer_count(1)).unwrap()[0];
        d.begin_command_buffer(list, &vk::CommandBufferBeginInfo::default()).unwrap();
        for value in 1..=8u32 {
            d.cmd_fill_buffer(list, b, 0, vk::WHOLE_SIZE, value * 0x0101_0101);
        }
        d.end_command_buffer(list).unwrap();
        let after = d.create_fence(&vk::FenceCreateInfo::default(), None).unwrap();
        card.submit(&[list], &[], &[], vk::Fence::null()).unwrap();
        card.submit(&[], &[], &[], after).unwrap();
        d.wait_for_fences(&[after], true, 30_000_000_000).unwrap();
        let p = d.map_memory(m, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty()).unwrap() as *const u8;
        assert_eq!((*p, *p.add(size as usize - 1)), (8, 8), "the fills were done when the fence was signalled, on {}", card.name());
        d.unmap_memory(m);
        // Several threads submit at once: each is taken in turn (the queue's lock), none is lost.
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    for _ in 0..16 {
                        card.run(|_| {}).unwrap();
                    }
                });
            }
        });
        d.destroy_fence(after, None);
        d.destroy_command_pool(pool, None);
        d.destroy_buffer(b, None);
        d.free_memory(m, None);
    }
}

/// What the card says of a format is its own word: the formats every Vulkan card must have
/// are there, a picture too large is refused, and the figures read at opening are in range.
#[test]
fn the_card_answers_for_formats_and_its_descriptor_limits() {
    let card = Card::open().unwrap();
    use vk::FormatFeatureFlags as F;
    let rgba = card.format_properties(vk::Format::R8G8B8A8_UNORM).optimal_tiling_features;
    assert!(rgba.contains(F::SAMPLED_IMAGE | F::SAMPLED_IMAGE_FILTER_LINEAR | F::COLOR_ATTACHMENT | F::COLOR_ATTACHMENT_BLEND), "the specification's required uses of R8G8B8A8_UNORM: {rgba:?}");
    assert!(!rgba.contains(F::DEPTH_STENCIL_ATTACHMENT));
    let depth = [vk::Format::D32_SFLOAT, vk::Format::X8_D24_UNORM_PACK32].iter().any(|f| card.format_properties(*f).optimal_tiling_features.contains(F::DEPTH_STENCIL_ATTACHMENT));
    assert!(depth, "one of the two depth formats a card must have");
    let usage = vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST;
    let limits = card.image_format_properties(vk::Format::R8G8B8A8_UNORM, vk::ImageType::TYPE_2D, usage, vk::ImageCreateFlags::empty()).unwrap();
    assert!(limits.max_extent.width >= 4096 && limits.max_mip_levels >= 13 && limits.sample_counts.contains(vk::SampleCountFlags::TYPE_1), "{limits:?}");
    assert!(card.image_format_properties(vk::Format::R8G8B8A8_UNORM, vk::ImageType::TYPE_2D, vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT, vk::ImageCreateFlags::empty()).is_none(), "a colour format is no depth target");
    assert_eq!(card.format_properties(vk::Format::BC1_RGBA_UNORM_BLOCK).optimal_tiling_features.contains(F::SAMPLED_IMAGE), card.facts().core.texture_compression_bc == vk::TRUE);
    let f = card.facts();
    assert!(f.max_sampler_anisotropy >= 1.0);
    if f.descriptor_indexing {
        assert!(f.max_set_sampled_images > 0 && f.max_set_samplers > 0 && f.max_set_storage_images > 0 && f.max_set_uniform_buffers > 0 && f.max_set_storage_buffers > 0);
    }
    eprintln!("{}: shows on windows {}, update-after-bind sampled pictures a set {}, samplers a set {}, all pools {}", card.name(), card.shows(), f.max_set_sampled_images, f.max_set_samplers, f.max_update_after_bind_descriptors);
}

/// The card's clock read with the processor's monotonic clock, where the card can: both move
/// forward, and the monotonic reading is now; else the reason names the extension.
#[test]
fn the_cards_clock_is_read_with_the_monotonic_clock_or_the_reason_given() {
    let card = Card::open().unwrap();
    let f = card.facts();
    println!("{}: timestamps of {} bits, {} ns a tick, precise occlusion {}, calibrated {}", card.name(), f.timestamp_bits, f.timestamp_period, f.occlusion_query_precise, f.calibrated_timestamps);
    assert!(f.timestamp_bits == 0 || (36..=64).contains(&f.timestamp_bits), "Vulkan's range for valid bits");
    match card.calibrated() {
        Ok((gpu, ns, deviation)) => {
            assert!(f.calibrated_timestamps);
            let now = std::time::Instant::now();
            let mut t = [0i64; 2];
            extern "C" {
                fn clock_gettime(clock: i32, t: *mut [i64; 2]) -> i32;
            }
            unsafe { clock_gettime(1, &mut t) };
            let mono = t[0] as u64 * 1_000_000_000 + t[1] as u64;
            assert!(mono >= ns && mono - ns < 1_000_000_000, "the monotonic reading {ns} is now ({mono})");
            std::thread::sleep(std::time::Duration::from_millis(5));
            let (gpu2, ns2, _) = card.calibrated().unwrap();
            assert!(gpu2 > gpu && ns2 > ns);
            // Five milliseconds or more on both clocks (the card's in its ticks).
            assert!((gpu2 - gpu) as f64 * f.timestamp_period as f64 >= 4_000_000.0, "{} ticks", gpu2 - gpu);
            println!("deviation {deviation} ns, {:?} for the second read", now.elapsed());
        }
        Err(e) => {
            assert!(!f.calibrated_timestamps && e.contains("VK_EXT_calibrated_timestamps"), "{e}");
            println!("skipped: {e}");
        }
    }
}

#[test]
fn an_address_is_named_by_the_range_bound_over_it_or_the_ranges_unbound_that_held_it() {
    let mut r = bindings::Record::default();
    r.note(true, vk::ObjectType::DESCRIPTOR_POOL, 0x11, 0xffff_8000_0000_1000, 0x1000);
    r.note(true, vk::ObjectType::BUFFER, 0x22, 0x8000_0000_4000, 0x2000);
    r.note(false, vk::ObjectType::BUFFER, 0x22, 0x8000_0000_4000, 0x2000);
    // Compared on the low 48 bits: a sign-extended report and a plain fault address meet.
    let s = r.holder(0x8000_0000_1800);
    assert!(s.starts_with("0x800000001800 is in the bound range of DESCRIPTOR_POOL 0x11 at 0x800000001000..0x800000002000 (+0x800, bound "), "{s}");
    let s = r.holder(0x8000_0000_5000);
    assert!(s.starts_with("0x800000005000 is in no bound range (nearest below: DESCRIPTOR_POOL 0x11 at 0x800000001000..0x800000002000 (0x1000 bytes), the address 0x3000 past its end; nearest above: none); of the last 1 unbound, these held it: BUFFER 0x22 at 0x800000004000..0x800000006000 unbound "), "{s}");
    assert_eq!((r.binds, r.unbinds), (2, 1));
    assert_eq!(bindings::readings(0x80_01f8_2000), vec![("as reported", 0x80_01f8_2000), ("with bits 39..36 as 47..44", 0x8000_01f8_2000), ("shifted up eight bits", 0x8001_f820_0000)]);
    assert_eq!(bindings::readings(0xffff_8001_0000_1000), vec![("as reported", 0x8001_0000_1000)]);
    assert_eq!((bindings::top_nibble_moved(0x80_01f8_2000), bindings::top_nibble_moved(0x8000_01f8_2000), bindings::top_nibble_moved(0x1234)), (0x8000_01f8_2000, 0x8000_01f8_2000, 0x1234));
    assert!(r.holder(0x10).ends_with("of the last 1 unbound, none held it"));
    // A range bound where another was: both named (a read through what was made for the old one).
    r.note(true, vk::ObjectType::IMAGE, 0x33, 0x8000_0000_4000, 0x1000);
    let s = r.holder(0x8000_0000_4800);
    assert!(s.starts_with("0x800000004800 is in the bound range of IMAGE 0x33 at 0x800000004000..0x800000005000 (+0x800, bound ") && s.contains("; before, of the last 1 unbound: BUFFER 0x22 at 0x800000004000..0x800000006000 unbound "), "{s}");
}

#[test]
fn the_driver_reports_the_card_addresses_it_binds_where_it_can() {
    let card = Card::open().unwrap();
    let (b, _) = buffer(&card, 1 << 16, vk::BufferUsageFlags::STORAGE_BUFFER);
    let memory = card.allocate(card_requirements(&card, b), 1 << 16, vk::MemoryPropertyFlags::DEVICE_LOCAL).unwrap();
    unsafe { card.device.bind_buffer_memory(b, memory, 0) }.unwrap();
    match bindings::counts() {
        // A card with the report: its memory's range among the bound ones.
        Some((binds, _)) => assert!(binds > 0),
        None => println!("{} reports no address bindings (VK_EXT_device_address_binding_report)", card.name()),
    }
    unsafe {
        card.device.destroy_buffer(b, None);
        card.device.free_memory(memory, None);
    }
}

fn card_requirements(card: &Card, b: vk::Buffer) -> vk::MemoryRequirements {
    unsafe { card.device.get_buffer_memory_requirements(b) }
}

/// Why a settle (`Card::settle_addresses_to`) can take as long as the card's work in flight: a
/// new card address range enters the card's address map at once while the card runs long work,
/// but when memory was freed just before, only once all the work given before the free has
/// finished (the range taken out waits for it, and every range made after waits in line). Measured on the RX
/// 6950 XT (RADV): 0.06 ms against 694 ms, 30 ms into a 720 ms submission. Slow (seconds) and of
/// the driver, not of this crate: run alone, `-- --ignored`.
#[test]
#[ignore = "a measurement of the driver (seconds of card work): cargo test -p vk --offline --lib a_new_range_waits_for_the_work -- --ignored --nocapture"]
fn a_new_range_waits_for_the_work_given_before_a_free_and_only_then() {
    let card = Card::open().unwrap();
    if card.settle.is_none() {
        return println!("skipped: {} has no settle queue", card.name);
    }
    let d = &card.device;
    let size = 256u64 << 20;
    let (big, req) = buffer(&card, size, vk::BufferUsageFlags::TRANSFER_DST);
    let ty = card.memory_type(req.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL).unwrap();
    let mem = card.allocate_type(ty, req.size).unwrap();
    unsafe { d.bind_buffer_memory(big, mem, 0) }.unwrap();
    let pool = unsafe { d.create_command_pool(&vk::CommandPoolCreateInfo::default().queue_family_index(card.family), None) }.unwrap();
    let cb = unsafe { d.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(pool).level(vk::CommandBufferLevel::PRIMARY).command_buffer_count(1)) }.unwrap()[0];
    unsafe { d.begin_command_buffer(cb, &vk::CommandBufferBeginInfo::default()) }.unwrap();
    for k in 0..1500u32 {
        unsafe { d.cmd_fill_buffer(cb, big, 0, vk::WHOLE_SIZE, k) };
    }
    unsafe { d.end_command_buffer(cb) }.unwrap();
    let mut took = Vec::new();
    for free_first in [false, true] {
        let small = card.allocate_type(ty, 1 << 20).unwrap();
        card.settle_addresses().unwrap();
        let fence = unsafe { d.create_fence(&vk::FenceCreateInfo::default(), None) }.unwrap();
        let t0 = std::time::Instant::now();
        card.submit(&[cb], &[], &[], fence).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        if free_first {
            unsafe { card.free(small, ty, 1 << 20) };
        }
        let fresh = card.allocate_type(ty, 1 << 20).unwrap();
        let t = std::time::Instant::now();
        card.settle_addresses().unwrap();
        let settle = t.elapsed();
        unsafe { d.wait_for_fences(&[fence], true, u64::MAX) }.unwrap();
        let ran = t0.elapsed();
        println!("on {}: memory freed first {free_first}: the new range settled in {settle:?}; the work ran {ran:?}, the range made {:?} in", card.name, t - t0);
        took.push((settle, ran - (t - t0)));
        unsafe {
            d.destroy_fence(fence, None);
            card.free(fresh, ty, 1 << 20);
            if !free_first {
                card.free(small, ty, 1 << 20);
            }
        }
    }
    unsafe {
        d.destroy_command_pool(pool, None);
        d.destroy_buffer(big, None);
        card.free(mem, ty, req.size);
    }
    assert!(took[0].0 * 10 < took[0].1, "with nothing freed, a new range settles long before the work ends: {:?}", took[0]);
    assert!(took[1].0 * 10 > took[1].1 * 8, "with memory freed first, it settles only about when the work ends: {:?}", took[1]);
}

/// How fast the card reads and writes a buffer by where its memory lives (a measurement, `-- --ignored`).
#[cfg(target_os = "linux")]
mod memory_speed;
