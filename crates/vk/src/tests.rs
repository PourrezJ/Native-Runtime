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
