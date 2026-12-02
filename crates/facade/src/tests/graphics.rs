//! Textures, descriptor heaps, fences, queues, lists and the swap chain, through the
//! bindings' own names, on the process's card: what a list records is run by the card and
//! read back, so each proof is of bytes the card wrote.

use super::*;
use crate::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
use std::mem::ManuallyDrop;

/// A queue, an allocator, an open list and a fence: what records and runs a test's commands.
pub(super) struct Rig {
    pub(super) dev: ID3D12Device,
    pub(super) queue: ID3D12CommandQueue,
    pub(super) allocator: ID3D12CommandAllocator,
    pub(super) list: ID3D12GraphicsCommandList,
    pub(super) fence: ID3D12Fence,
    pub(super) event: HANDLE,
    pub(super) signalled: u64,
}

impl Rig {
    pub(super) unsafe fn new(dev: &ID3D12Device) -> Rig {
        unsafe {
            let queue: ID3D12CommandQueue = dev.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }).unwrap();
            let allocator: ID3D12CommandAllocator = dev.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let list: ID3D12GraphicsCommandList = dev.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
            Rig { dev: dev.clone(), queue, allocator, list, fence: dev.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap(), event: CreateEventW(None, false, false, None).unwrap(), signalled: 0 }
        }
    }

    /// What the list recorded is executed and waited for through the fence; the list then
    /// records anew.
    pub(super) unsafe fn run(&mut self) {
        unsafe {
            self.list.Close().unwrap();
            self.queue.ExecuteCommandLists(&[Some(self.list.cast().unwrap())]);
            self.signalled += 1;
            self.queue.Signal(&self.fence, self.signalled).unwrap();
            self.fence.SetEventOnCompletion(self.signalled, self.event).unwrap();
            assert_eq!(WaitForSingleObject(self.event, 30_000), WAIT_OBJECT_0, "the card finished the list");
            assert_eq!(self.fence.GetCompletedValue(), self.signalled);
            self.dev.GetDeviceRemovedReason().unwrap();
            self.allocator.Reset().unwrap();
            self.list.Reset(&self.allocator, None).unwrap();
        }
    }

    /// One subresource of `texture`, which is in state `state`, copied to a read-back buffer
    /// laid out as GetCopyableFootprints says: its bytes row by row without the padding
    /// between rows, and the footprint.
    pub(super) unsafe fn read(&mut self, texture: &ID3D12Resource, subresource: u32, state: D3D12_RESOURCE_STATES) -> (Vec<u8>, D3D12_PLACED_SUBRESOURCE_FOOTPRINT) {
        unsafe {
            let (mut fp, mut rows, mut row_bytes, mut total) = (D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(), 0u32, 0u64, 0u64);
            self.dev.GetCopyableFootprints(&texture.GetDesc(), subresource, 1, 0, Some(&mut fp), Some(&mut rows), Some(&mut row_bytes), Some(&mut total));
            assert!(total != u64::MAX && total > 0, "subresource {subresource} has a footprint");
            let back = committed(&self.dev, D3D12_HEAP_TYPE_READBACK, total);
            self.list.ResourceBarrier(&[transition(texture, state, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            self.list.CopyTextureRegion(&placed(&back, fp), 0, 0, 0, &indexed(texture, subresource), None);
            self.list.ResourceBarrier(&[transition(texture, D3D12_RESOURCE_STATE_COPY_SOURCE, state)]);
            self.run();
            let mut p = std::ptr::null_mut();
            back.Map(0, None, Some(&mut p)).unwrap();
            let all = std::slice::from_raw_parts(p as *const u8, total as usize);
            let mut out = Vec::new();
            for row in 0..(rows * fp.Footprint.Depth) as usize {
                out.extend_from_slice(&all[row * fp.Footprint.RowPitch as usize..][..row_bytes as usize]);
            }
            (out, fp)
        }
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.event);
        }
    }
}

/// A resource in a structure that holds one without a reference of its own, as the callers
/// of these calls write it.
pub(super) unsafe fn held(resource: &ID3D12Resource) -> ManuallyDrop<Option<ID3D12Resource>> {
    unsafe { std::mem::transmute_copy(resource) }
}

pub(super) unsafe fn transition(resource: &ID3D12Resource, before: D3D12_RESOURCE_STATES, after: D3D12_RESOURCE_STATES) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 { Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER { pResource: unsafe { held(resource) }, Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, StateBefore: before, StateAfter: after }) },
    }
}

/// A copy location: a texture's subresource, and a buffer laid out by a footprint.
pub(super) unsafe fn indexed(texture: &ID3D12Resource, subresource: u32) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION { pResource: unsafe { held(texture) }, Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: subresource } }
}
pub(super) unsafe fn placed(buffer: &ID3D12Resource, footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION { pResource: unsafe { held(buffer) }, Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT, Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint } }
}

/// A two-dimensional texture's description.
pub(super) fn texture_of(width: u64, height: u32, layers: u16, levels: u16, format: i32, flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D, Width: width, Height: height, DepthOrArraySize: layers, MipLevels: levels, Format: DXGI_FORMAT(format), SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Flags: flags, ..Default::default() }
}

/// A texture with memory of its own in a default heap, in `state`.
pub(super) unsafe fn texture(dev: &ID3D12Device, desc: &D3D12_RESOURCE_DESC, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
    let mut r: Option<ID3D12Resource> = None;
    unsafe { dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut r) }.unwrap();
    r.unwrap()
}

/// A descriptor heap that is not shader-visible, and its first handle.
pub(super) unsafe fn heap_of(dev: &ID3D12Device, ty: D3D12_DESCRIPTOR_HEAP_TYPE, slots: u32) -> (ID3D12DescriptorHeap, D3D12_CPU_DESCRIPTOR_HANDLE) {
    let heap: ID3D12DescriptorHeap = unsafe { dev.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: ty, NumDescriptors: slots, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE, NodeMask: 0 }) }.unwrap();
    let start = unsafe { heap.GetCPUDescriptorHandleForHeapStart() };
    (heap, start)
}

pub(super) fn slot(start: D3D12_CPU_DESCRIPTOR_HANDLE, index: usize) -> D3D12_CPU_DESCRIPTOR_HANDLE {
    D3D12_CPU_DESCRIPTOR_HANDLE { ptr: start.ptr + index * 64 }
}

const TARGET: D3D12_RESOURCE_FLAGS = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
const RGBA8: i32 = 28;

#[test]
fn a_texture_is_sized_placed_cleared_through_a_list_and_read_back_pixel_exact() {
    unsafe {
        let dev = device();
        let mut rig = Rig::new(&dev);
        // What an allocation needs for a render target with all its levels: whole 64 KiB
        // lines, on a 64 KiB line at least, and no less than its texels.
        let desc = texture_of(64, 64, 1, 0, RGBA8, TARGET);
        let info = dev.GetResourceAllocationInfo(0, &[desc]);
        assert!(info.SizeInBytes != u64::MAX && info.SizeInBytes % LINE as u64 == 0 && info.Alignment % LINE as u64 == 0 && info.Alignment != 0, "{info:?}");
        assert!(info.SizeInBytes >= 64 * 64 * 4 * 4 / 3, "{info:?}");
        // The newer forms answer the same, and each resource's own place in the allocation.
        let d1 = D3D12_RESOURCE_DESC1 { Dimension: desc.Dimension, Width: 64, Height: 64, DepthOrArraySize: 1, MipLevels: 0, Format: desc.Format, SampleDesc: desc.SampleDesc, Flags: TARGET, ..Default::default() };
        let mut each = [D3D12_RESOURCE_ALLOCATION_INFO1::default(); 2];
        let two = dev.cast::<ID3D12Device8>().unwrap().GetResourceAllocationInfo2(0, 2, [d1, d1].as_ptr(), Some(each.as_mut_ptr()));
        assert_eq!((each[0].Offset, each[0].SizeInBytes, each[1].SizeInBytes), (0, info.SizeInBytes, info.SizeInBytes));
        assert_eq!((each[1].Offset, two.SizeInBytes, two.Alignment), (info.SizeInBytes.next_multiple_of(info.Alignment), each[1].Offset + info.SizeInBytes, info.Alignment));
        let (cast, count) = ([DXGI_FORMAT(29)], [1u32]);
        let lists = [cast.as_ptr()];
        let three = dev.cast::<ID3D12Device12>().unwrap().GetResourceAllocationInfo3(0, 1, &d1, Some(count.as_ptr()), Some(lists.as_ptr()), None);
        assert!(three.SizeInBytes != u64::MAX && three.SizeInBytes >= info.SizeInBytes, "a castable texture is sized too: {three:?}");
        // A texture nothing can size: no format in the table; a size no card has.
        assert_eq!(dev.GetResourceAllocationInfo(0, &[texture_of(64, 64, 1, 1, 88, TARGET)]).SizeInBytes, u64::MAX);
        assert_eq!(dev.GetResourceAllocationInfo(0, &[texture_of(1 << 20, 1 << 20, 1, 1, RGBA8, TARGET)]).SizeInBytes, u64::MAX);

        // A heap of exactly that size takes the texture; one a line smaller does not.
        let heap_of_size = |bytes: u64| {
            let mut heap: Option<ID3D12Heap> = None;
            dev.CreateHeap(&D3D12_HEAP_DESC { SizeInBytes: bytes, Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, Alignment: 0, Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES }, &mut heap).unwrap();
            heap.unwrap()
        };
        let mut placed_one: Option<ID3D12Resource> = None;
        dev.CreatePlacedResource(&heap_of_size(info.SizeInBytes), 0, &desc, D3D12_RESOURCE_STATE_RENDER_TARGET, None, &mut placed_one).unwrap();
        let target = placed_one.unwrap();
        let mut none: Option<ID3D12Resource> = None;
        if info.SizeInBytes > LINE as u64 {
            assert_eq!(dev.CreatePlacedResource(&heap_of_size(info.SizeInBytes - LINE as u64), 0, &desc, D3D12_RESOURCE_STATE_RENDER_TARGET, None, &mut none).unwrap_err().code(), E_INVALIDARG, "a heap too small");
        }
        assert_eq!(dev.CreatePlacedResource(&heap_of_size(2 * info.SizeInBytes), 0x1000, &desc, D3D12_RESOURCE_STATE_RENDER_TARGET, None, &mut none).unwrap_err().code(), E_INVALIDARG, "off the texture's line");
        assert!(none.is_none());
        // Its description comes back with the levels counted; it has no card address and no mapping.
        assert_eq!((target.GetDesc().MipLevels, target.GetDesc().Format, target.GetGPUVirtualAddress()), (7, DXGI_FORMAT(RGBA8), 0));
        let mut at = std::ptr::null_mut();
        assert_eq!(target.Map(0, None, Some(&mut at)).unwrap_err().code(), E_NOTIMPL);

        // Level 0 cleared through the default view, level 1 through a view of its own, each
        // read back whole: every texel is the colour, to the byte.
        let (_views, views) = heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 4);
        dev.CreateRenderTargetView(&target, None, slot(views, 0));
        let level1 = D3D12_RENDER_TARGET_VIEW_DESC { Format: DXGI_FORMAT(RGBA8), ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D, Anonymous: D3D12_RENDER_TARGET_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_RTV { MipSlice: 1, PlaneSlice: 0 } } };
        (dev.vtable().CreateRenderTargetView)(dev.as_raw(), target.as_raw(), &level1, slot(views, 1));
        rig.list.ClearRenderTargetView(slot(views, 0), &[1.0, 0.5, 0.0, 1.0], None);
        let colour = [0.0f32, 1.0, 0.25, 0.0];
        (rig.list.vtable().ClearRenderTargetView)(rig.list.as_raw(), slot(views, 1), colour.as_ptr(), 0, std::ptr::null());
        let (level0, fp0) = rig.read(&target, 0, D3D12_RESOURCE_STATE_RENDER_TARGET);
        assert_eq!((fp0.Footprint.Width, fp0.Footprint.Height, fp0.Footprint.RowPitch, level0.len()), (64, 64, 256, 64 * 64 * 4));
        assert!(level0.chunks_exact(4).all(|p| p == [255, 128, 0, 255]), "level 0 on {}: {:?}", dev.card().name(), &level0[..8]);
        let (bytes1, fp1) = rig.read(&target, 1, D3D12_RESOURCE_STATE_RENDER_TARGET);
        assert_eq!((fp1.Footprint.Width, bytes1.len()), (32, 32 * 32 * 4));
        assert!(bytes1.chunks_exact(4).all(|p| p == [0, 255, 64, 0]), "level 1: {:?}", &bytes1[..8]);
        // Level 0 is still what it was: the second clear touched its own level only.
        assert!(rig.read(&target, 0, D3D12_RESOURCE_STATE_RENDER_TARGET).0.chunks_exact(4).all(|p| p == [255, 128, 0, 255]));
        // A clear of rectangles is not yet written: nothing is cleared, and the texels stay.
        rig.list.ClearRenderTargetView(slot(views, 0), &[0.0; 4], Some(&[RECT { left: 0, top: 0, right: 8, bottom: 8 }]));
        assert!(rig.read(&target, 0, D3D12_RESOURCE_STATE_RENDER_TARGET).0.chunks_exact(4).all(|p| p == [255, 128, 0, 255]));
        // A handle that holds no view, and one that is no slot's, clear nothing (and say so).
        rig.list.ClearRenderTargetView(slot(views, 3), &[0.0; 4], None);
        rig.list.ClearRenderTargetView(D3D12_CPU_DESCRIPTOR_HANDLE { ptr: 0x5800_0000_1000 }, &[0.0; 4], None);
        rig.run();

        // An integer format takes the colour's whole numbers.
        let ints = texture(&dev, &texture_of(16, 16, 1, 1, 42, TARGET), D3D12_RESOURCE_STATE_RENDER_TARGET);
        dev.CreateRenderTargetView(&ints, None, slot(views, 2));
        rig.list.ClearRenderTargetView(slot(views, 2), &[70000.0, 0.0, 0.0, 0.0], None);
        let (words, _) = rig.read(&ints, 0, D3D12_RESOURCE_STATE_RENDER_TARGET);
        assert!(words.chunks_exact(4).all(|p| u32::from_le_bytes(p.try_into().unwrap()) == 70000));

        // A typeless texture viewed as sRGB: the colour is linear light, and the bytes
        // written are its sRGB encoding (0.5 is 188, to a rounding).
        let typeless = texture(&dev, &texture_of(16, 16, 1, 1, 27, TARGET), D3D12_RESOURCE_STATE_RENDER_TARGET);
        let srgb = D3D12_RENDER_TARGET_VIEW_DESC { Format: DXGI_FORMAT(29), ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D, ..Default::default() };
        dev.CreateRenderTargetView(&typeless, Some(&srgb), slot(views, 2));
        rig.list.ClearRenderTargetView(slot(views, 2), &[0.5, 0.5, 0.5, 0.5], None);
        let (encoded, fp) = rig.read(&typeless, 0, D3D12_RESOURCE_STATE_RENDER_TARGET);
        assert_eq!(fp.Footprint.Format, DXGI_FORMAT(27));
        assert!(encoded.chunks_exact(4).all(|p| (187..=188).contains(&p[0]) && p[0] == p[1] && p[1] == p[2] && (127..=128).contains(&p[3])), "{:?}", &encoded[..4]);

        // One layer of an array cleared through a view of that layer: the others keep theirs.
        let array = texture(&dev, &texture_of(8, 8, 3, 1, RGBA8, TARGET), D3D12_RESOURCE_STATE_RENDER_TARGET);
        dev.CreateRenderTargetView(&array, None, slot(views, 2));
        rig.list.ClearRenderTargetView(slot(views, 2), &[0.0, 0.0, 1.0, 1.0], None);
        let middle = D3D12_RENDER_TARGET_VIEW_DESC { Format: DXGI_FORMAT(RGBA8), ViewDimension: D3D12_RTV_DIMENSION(5), Anonymous: D3D12_RENDER_TARGET_VIEW_DESC_0 { Texture2DArray: D3D12_TEX2D_ARRAY_RTV { MipSlice: 0, FirstArraySlice: 1, ArraySize: 1, PlaneSlice: 0 } } };
        dev.CreateRenderTargetView(&array, Some(&middle), slot(views, 2));
        rig.list.ClearRenderTargetView(slot(views, 2), &[1.0, 0.0, 0.0, 1.0], None);
        for (layer, texel) in [(0, [0, 0, 255, 255]), (1, [255, 0, 0, 255]), (2, [0, 0, 255, 255])] {
            assert!(rig.read(&array, layer, D3D12_RESOURCE_STATE_RENDER_TARGET).0.chunks_exact(4).all(|p| p == texel), "layer {layer}");
        }

        // A texture made in a barrier layout and moved with an enhanced barrier (the newer
        // maker, with a castable format): cleared as a render target, read as a copy source.
        let mut newer: Option<ID3D12Resource> = None;
        let d1 = D3D12_RESOURCE_DESC1 { MipLevels: 1, Width: 16, Height: 16, ..d1 };
        dev.cast::<ID3D12Device10>().unwrap().CreateCommittedResource3(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &d1, D3D12_BARRIER_LAYOUT_RENDER_TARGET, None, None, Some(&cast), &mut newer).unwrap();
        let newer = newer.unwrap();
        dev.CreateRenderTargetView(&newer, None, slot(views, 2));
        rig.list.ClearRenderTargetView(slot(views, 2), &[0.0, 0.0, 0.0, 1.0], None);
        let moved = [D3D12_TEXTURE_BARRIER { SyncBefore: D3D12_BARRIER_SYNC_ALL, SyncAfter: D3D12_BARRIER_SYNC_COPY, AccessBefore: D3D12_BARRIER_ACCESS_RENDER_TARGET, AccessAfter: D3D12_BARRIER_ACCESS_COPY_SOURCE, LayoutBefore: D3D12_BARRIER_LAYOUT_RENDER_TARGET, LayoutAfter: D3D12_BARRIER_LAYOUT_COPY_SOURCE, pResource: held(&newer), Subresources: D3D12_BARRIER_SUBRESOURCE_RANGE { IndexOrFirstMipLevel: u32::MAX, ..Default::default() }, Flags: D3D12_TEXTURE_BARRIER_FLAG_NONE }];
        let group = [D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_TEXTURE, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pTextureBarriers: moved.as_ptr() } }];
        rig.list.cast::<ID3D12GraphicsCommandList7>().unwrap().Barrier(&group);
        // (In the copy-source layout now: read with no further transition.)
        assert!(rig.read(&newer, 0, D3D12_RESOURCE_STATE_COPY_SOURCE).0.chunks_exact(4).all(|p| p == [0, 0, 0, 255]));
        // A castable format whose texels are of another size is refused.
        let mut refused: Option<ID3D12Resource> = None;
        assert_eq!(dev.cast::<ID3D12Device10>().unwrap().CreateCommittedResource3(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &d1, D3D12_BARRIER_LAYOUT_COMMON, None, None, Some(&[DXGI_FORMAT(10)]), &mut refused).unwrap_err().code(), E_INVALIDARG);
    }
}

#[test]
fn depth_and_stencil_are_cleared_plane_by_plane_and_read_back() {
    unsafe {
        let dev = device();
        let mut rig = Rig::new(&dev);
        let depth_flag = D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL;
        let (_views, views) = heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_DSV, 2);
        // Depth alone, made typeless as a game makes it and viewed as D32.
        let depth = texture(&dev, &texture_of(32, 16, 1, 1, 39, depth_flag), D3D12_RESOURCE_STATE_DEPTH_WRITE);
        let view = D3D12_DEPTH_STENCIL_VIEW_DESC { Format: DXGI_FORMAT(40), ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D, ..Default::default() };
        dev.CreateDepthStencilView(&depth, Some(&view), slot(views, 0));
        rig.list.ClearDepthStencilView(slot(views, 0), D3D12_CLEAR_FLAG_DEPTH, 0.25, 0, None);
        let (texels, fp) = rig.read(&depth, 0, D3D12_RESOURCE_STATE_DEPTH_WRITE);
        assert_eq!((fp.Footprint.Width, fp.Footprint.Height, texels.len()), (32, 16, 32 * 16 * 4));
        assert!(texels.chunks_exact(4).all(|p| f32::from_le_bytes(p.try_into().unwrap()) == 0.25));

        // Depth with stencil, where the card has the format: two planes, each cleared and
        // each read as Direct3D copies it (the depth as four bytes, the stencil as one).
        let both = texture_of(16, 16, 1, 1, 20, depth_flag);
        if dev.GetResourceAllocationInfo(0, &[both]).SizeInBytes == u64::MAX {
            println!("skipped: {} makes no depth 32 with stencil picture", dev.card().name());
            return;
        }
        let both = texture(&dev, &both, D3D12_RESOURCE_STATE_DEPTH_WRITE);
        dev.CreateDepthStencilView(&both, None, slot(views, 1));
        rig.list.ClearDepthStencilView(slot(views, 1), D3D12_CLEAR_FLAG_DEPTH | D3D12_CLEAR_FLAG_STENCIL, 0.5, 9, None);
        let (d, fd) = rig.read(&both, 0, D3D12_RESOURCE_STATE_DEPTH_WRITE);
        let (s, fs) = rig.read(&both, 1, D3D12_RESOURCE_STATE_DEPTH_WRITE);
        assert_eq!((fd.Footprint.Format, fs.Footprint.Format, d.len(), s.len()), (DXGI_FORMAT(39), DXGI_FORMAT(60), 16 * 16 * 4, 16 * 16));
        assert!(d.chunks_exact(4).all(|p| f32::from_le_bytes(p.try_into().unwrap()) == 0.5) && s.iter().all(|&b| b == 9));
        // The stencil alone cleared again: the depth keeps its value.
        (rig.list.vtable().ClearDepthStencilView)(rig.list.as_raw(), slot(views, 1), D3D12_CLEAR_FLAG_STENCIL, 1.0, 200, 0, std::ptr::null());
        assert!(rig.read(&both, 1, D3D12_RESOURCE_STATE_DEPTH_WRITE).0.iter().all(|&b| b == 200));
        assert!(rig.read(&both, 0, D3D12_RESOURCE_STATE_DEPTH_WRITE).0.chunks_exact(4).all(|p| f32::from_le_bytes(p.try_into().unwrap()) == 0.5));
    }
}

#[test]
fn bytes_go_from_a_buffer_to_a_texture_between_textures_and_back_unchanged() {
    unsafe {
        let dev = device();
        let mut rig = Rig::new(&dev);
        // A pattern in an upload buffer, laid out as the footprint of a 20x12 texture says.
        let desc = texture_of(20, 12, 1, 1, RGBA8, D3D12_RESOURCE_FLAG_NONE);
        let (mut fp, mut total) = (D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(), 0u64);
        dev.GetCopyableFootprints(&desc, 0, 1, 0, Some(&mut fp), None, None, Some(&mut total));
        assert_eq!((fp.Footprint.RowPitch, total), (256, 256 * 11 + 80));
        let up = committed(&dev, D3D12_HEAP_TYPE_UPLOAD, total);
        let mut p = std::ptr::null_mut();
        up.Map(0, None, Some(&mut p)).unwrap();
        let texel = |x: usize, y: usize| [x as u8, y as u8, (x * y) as u8, 255];
        for y in 0..12 {
            for x in 0..20 {
                std::ptr::copy_nonoverlapping(texel(x, y).as_ptr(), (p as *mut u8).add(y * 256 + x * 4), 4);
            }
        }
        // Buffer to texture; a box of it to a place in a second texture; all of the second to a third.
        let first = texture(&dev, &desc, D3D12_RESOURCE_STATE_COPY_DEST);
        let second = texture(&dev, &texture_of(32, 32, 1, 1, RGBA8, TARGET), D3D12_RESOURCE_STATE_RENDER_TARGET);
        let third = texture(&dev, &texture_of(32, 32, 1, 1, RGBA8, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COPY_DEST);
        let (_views, views) = heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 1);
        dev.CreateRenderTargetView(&second, None, views);
        rig.list.ClearRenderTargetView(views, &[0.0, 0.0, 0.0, 0.0], None);
        rig.list.CopyTextureRegion(&indexed(&first, 0), 0, 0, 0, &placed(&up, fp), None);
        rig.list.ResourceBarrier(&[transition(&first, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE), transition(&second, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_DEST)]);
        let part = D3D12_BOX { left: 4, top: 2, front: 0, right: 14, bottom: 10, back: 1 };
        (rig.list.vtable().CopyTextureRegion)(rig.list.as_raw(), &indexed(&second, 0), 8, 16, 0, &indexed(&first, 0), &part);
        rig.list.ResourceBarrier(&[transition(&second, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        rig.list.CopyResource(&third, &second);
        let (got, _) = rig.read(&third, 0, D3D12_RESOURCE_STATE_COPY_DEST);
        for y in 0..32usize {
            for x in 0..32usize {
                let inside = (8..18).contains(&x) && (16..24).contains(&y);
                let want = if inside { texel(x - 8 + 4, y - 16 + 2) } else { [0; 4] };
                assert_eq!(got[(y * 32 + x) * 4..][..4], want, "texel {x},{y}");
            }
        }
        // And the first texture itself is the pattern, read whole.
        let (whole, _) = rig.read(&first, 0, D3D12_RESOURCE_STATE_COPY_SOURCE);
        assert!((0..12).all(|y| (0..20).all(|x| whole[(y * 20 + x) * 4..][..4] == texel(x, y))));

        // Buffers: a part of one copied into another, by method and by slot.
        let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 4096);
        rig.list.CopyBufferRegion(&back, 100, &up, 256, 80);
        (rig.list.vtable().CopyBufferRegion)(rig.list.as_raw(), back.as_raw(), 1000, up.as_raw(), 512, 80);
        rig.run();
        let mut q = std::ptr::null_mut();
        back.Map(0, None, Some(&mut q)).unwrap();
        let b = std::slice::from_raw_parts(q as *const u8, 4096);
        assert!((0..20).all(|x| b[100 + x * 4..][..4] == texel(x, 1) && b[1000 + x * 4..][..4] == texel(x, 2)) && b[..100].iter().all(|&v| v == 0));

        // A block-compressed texture where the card has BC: its blocks go in and come back
        // as bytes (rows of blocks, 256 apart in the buffer).
        let bc = texture_of(16, 8, 1, 1, 71, D3D12_RESOURCE_FLAG_NONE);
        if dev.card().facts().core.texture_compression_bc != 1 {
            println!("skipped: {} has no BC textures", dev.card().name());
            return;
        }
        let (mut rows, mut row_bytes) = (0u32, 0u64);
        dev.GetCopyableFootprints(&bc, 0, 1, 0, Some(&mut fp), Some(&mut rows), Some(&mut row_bytes), Some(&mut total));
        assert_eq!((rows, row_bytes, fp.Footprint.RowPitch, total), (2, 32, 256, 256 + 32));
        for i in 0..total as usize {
            *(p as *mut u8).add(i) = (i * 7 + 3) as u8;
        }
        let blocks = texture(&dev, &bc, D3D12_RESOURCE_STATE_COPY_DEST);
        rig.list.CopyTextureRegion(&indexed(&blocks, 0), 0, 0, 0, &placed(&up, fp), None);
        let (got, _) = rig.read(&blocks, 0, D3D12_RESOURCE_STATE_COPY_DEST);
        assert_eq!(got.len(), 64);
        assert!((0..2).all(|row| (0..32).all(|i| got[row * 32 + i] == ((row * 256 + i) * 7 + 3) as u8)));
    }
}

#[test]
fn copyable_footprints_are_direct3ds_arithmetic() {
    unsafe {
        let dev = device();
        // (offset, format, width, height, depth, row pitch), rows, row bytes, for a run of subresources; and the total.
        let ask = |desc: &D3D12_RESOURCE_DESC, first: u32, count: u32, base: u64| {
            let (mut fp, mut rows, mut sizes, mut total) = (vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); count as usize], vec![0u32; count as usize], vec![0u64; count as usize], 0u64);
            dev.GetCopyableFootprints(desc, first, count, base, Some(fp.as_mut_ptr()), Some(rows.as_mut_ptr()), Some(sizes.as_mut_ptr()), Some(&mut total));
            (fp.iter().zip(&rows).zip(&sizes).map(|((f, r), s)| (f.Offset, f.Footprint.Format.0, f.Footprint.Width, f.Footprint.Height, f.Footprint.Depth, f.Footprint.RowPitch, *r, *s)).collect::<Vec<_>>(), total)
        };
        let plain = D3D12_RESOURCE_FLAG_NONE;
        // One level of 32-bit texels: rows 256 bytes apart at least, the last row not padded.
        assert_eq!(ask(&texture_of(256, 256, 1, 1, RGBA8, plain), 0, 1, 0), (vec![(0, 28, 256, 256, 1, 1024, 256, 1024)], 262144));
        assert_eq!(ask(&texture_of(100, 50, 1, 1, RGBA8, plain), 0, 1, 0), (vec![(0, 28, 100, 50, 1, 512, 50, 400)], 512 * 49 + 400));
        // A base offset is added as it is; the total does not count it.
        assert_eq!(ask(&texture_of(100, 50, 1, 1, RGBA8, plain), 0, 1, 1024), (vec![(1024, 28, 100, 50, 1, 512, 50, 400)], 512 * 49 + 400));
        // A full chain of BC1 (8 bytes a 4x4 block): each level starts on a 512-byte line,
        // and the levels smaller than a block are one block.
        let (levels, total) = ask(&texture_of(256, 256, 1, 0, 71, plain), 0, 9, 0);
        assert_eq!(levels.iter().map(|l| l.0).collect::<Vec<_>>(), [0, 32768, 40960, 45056, 47104, 48128, 48640, 49152, 49664]);
        assert_eq!(levels.iter().map(|l| (l.2, l.3)).collect::<Vec<_>>(), [(256, 256), (128, 128), (64, 64), (32, 32), (16, 16), (8, 8), (4, 4), (4, 4), (4, 4)]);
        assert_eq!(levels.iter().map(|l| (l.5, l.6, l.7)).collect::<Vec<_>>(), [(512, 64, 512), (256, 32, 256), (256, 16, 128), (256, 8, 64), (256, 4, 32), (256, 2, 16), (256, 1, 8), (256, 1, 8), (256, 1, 8)]);
        assert_eq!(total, 49672);
        // Levels from the middle of a chain: offsets count from the first one asked.
        assert_eq!(ask(&texture_of(256, 256, 1, 0, 71, plain), 7, 2, 0), (vec![(0, 71, 4, 4, 1, 256, 1, 8), (512, 71, 4, 4, 1, 256, 1, 8)], 520));
        // An array's subresources: level by level within a layer, layer after layer.
        let (subs, total) = ask(&texture_of(8, 8, 2, 2, RGBA8, plain), 0, 4, 0);
        assert_eq!((subs.iter().map(|l| (l.0, l.2)).collect::<Vec<_>>(), total), (vec![(0, 8), (2048, 4), (3072, 8), (5120, 4)], 5120 + 256 * 3 + 16));
        // A volume: a level's slices follow one another, a row pitch apart per row.
        let volume = D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE3D, DepthOrArraySize: 4, ..texture_of(16, 16, 1, 2, 61, plain) };
        assert_eq!(ask(&volume, 0, 2, 0), (vec![(0, 61, 16, 16, 4, 256, 16, 16), (16384, 61, 8, 8, 2, 256, 8, 8)], 16384 + 256 * 15 + 8));
        // Depth with stencil: the depth plane as R32 typeless, then the stencil plane as R8 typeless.
        assert_eq!(ask(&texture_of(64, 64, 1, 1, 20, plain), 0, 2, 0), (vec![(0, 39, 64, 64, 1, 256, 64, 256), (16384, 60, 64, 64, 1, 256, 64, 64)], 16384 + 256 * 63 + 64));
        // A buffer is one row of its bytes.
        assert_eq!(ask(&buffer_of(1000, plain), 0, 1, 48), (vec![(48, 0, 1000, 1, 1, 1000, 1, 1000)], 1000));
        // What cannot be laid out is written all ones: subresources the texture has not, a format not in the table.
        let ones = (vec![(u64::MAX, -1, u32::MAX, u32::MAX, u32::MAX, u32::MAX, u32::MAX, u64::MAX)], u64::MAX);
        assert_eq!(ask(&texture_of(8, 8, 1, 1, RGBA8, plain), 1, 1, 0), ones);
        assert_eq!(ask(&texture_of(8, 8, 1, 1, 88, plain), 0, 1, 0), ones);
        // Outputs not asked for are not written (no place is given).
        let mut total = 7u64;
        dev.GetCopyableFootprints(&texture_of(4, 4, 1, 1, RGBA8, plain), 0, 1, 0, None, None, None, Some(&mut total));
        assert_eq!(total, 256 * 3 + 16);
    }
}

#[test]
fn a_fence_gets_its_value_only_after_the_work_before_it_and_a_queue_waits_on_one() {
    unsafe {
        let dev = device();
        // A fence is a number: made with one, given another from the processor's side.
        let fence: ID3D12Fence = dev.CreateFence(5, D3D12_FENCE_FLAG_SHARED).unwrap();
        assert_eq!(fence.GetCompletedValue(), 5);
        let event = CreateEventW(None, false, false, None).unwrap();
        fence.SetEventOnCompletion(9, event).unwrap();
        fence.Signal(8).unwrap();
        assert_eq!((fence.GetCompletedValue(), WaitForSingleObject(event, 0)), (8, WAIT_TIMEOUT), "not yet 9");
        assert_eq!((fence.vtable().Signal)(fence.as_raw(), 9), S_OK);
        assert_eq!(((fence.vtable().GetCompletedValue)(fence.as_raw()), WaitForSingleObject(event, 5000)), (9, WAIT_OBJECT_0));
        fence.SetEventOnCompletion(3, event).unwrap();
        assert_eq!(WaitForSingleObject(event, 5000), WAIT_OBJECT_0, "a value already reached sets the event at once");
        // With no event the call itself waits for the value.
        let (waiter, signaller) = (fence.clone(), fence.clone());
        let waiting = std::thread::spawn(move || {
            waiter.SetEventOnCompletion(20, HANDLE::default()).unwrap();
            waiter.GetCompletedValue()
        });
        std::thread::sleep(std::time::Duration::from_millis(50));
        signaller.Signal(20).unwrap();
        assert_eq!(waiting.join().unwrap(), 20);

        // A queue's Signal follows the queue's earlier calls: held behind a Wait on a gate,
        // it does not come until the gate has its value.
        let mut rig = Rig::new(&dev);
        let (gate, done): (ID3D12Fence, ID3D12Fence) = (dev.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap(), dev.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap());
        rig.queue.Wait(&gate, 1).unwrap();
        (rig.queue.vtable().Signal)(rig.queue.as_raw(), done.as_raw(), 1).unwrap();
        done.SetEventOnCompletion(1, event).unwrap();
        assert_eq!((WaitForSingleObject(event, 300), done.GetCompletedValue()), (WAIT_TIMEOUT, 0), "held behind the gate");
        gate.Signal(1).unwrap();
        assert_eq!((WaitForSingleObject(event, 10_000), done.GetCompletedValue()), (WAIT_OBJECT_0, 1));

        // The value comes only after the card has done the lists before it: a chain of copies
        // through eight buffers of 16 MiB, each from the one before, and when the fence has
        // its value the last buffer holds what the first was given.
        let len = 16 << 20;
        let first = committed(&dev, D3D12_HEAP_TYPE_UPLOAD, len as u64);
        let mut p = std::ptr::null_mut();
        first.Map(0, None, Some(&mut p)).unwrap();
        written(p as *mut u8, len);
        let mut chain = vec![first];
        for i in 0..8 {
            let next = committed(&dev, if i == 7 { D3D12_HEAP_TYPE_READBACK } else { D3D12_HEAP_TYPE_DEFAULT }, len as u64);
            rig.list.CopyBufferRegion(&next, 0, chain.last().unwrap(), 0, len as u64);
            // A barrier between a copy into a buffer and the copy out of it, as Direct3D's states ask.
            rig.list.ResourceBarrier(&[transition(&next, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            chain.push(next);
        }
        rig.list.Close().unwrap();
        (rig.queue.vtable().ExecuteCommandLists)(rig.queue.as_raw(), 1, &rig.list.as_raw());
        rig.queue.Signal(&done, 2).unwrap();
        done.SetEventOnCompletion(2, event).unwrap();
        assert_eq!(WaitForSingleObject(event, 60_000), WAIT_OBJECT_0);
        let mut q = std::ptr::null_mut();
        chain.last().unwrap().Map(0, None, Some(&mut q)).unwrap();
        assert!(std::slice::from_raw_parts(q as *const u8, len).iter().enumerate().all(|(i, &b)| b == pattern(i)), "the fence came after the copies");

        // The rules of recording: an allocator is not reset under an open list; a list is
        // closed once, and reset only when closed; by method and through the tables.
        rig.allocator.Reset().unwrap();
        rig.list.Reset(&rig.allocator, None).unwrap();
        assert_eq!(rig.allocator.Reset().unwrap_err().code(), E_FAIL, "a list is recording with it");
        assert_eq!(rig.list.Reset(&rig.allocator, None).unwrap_err().code(), E_FAIL, "still open");
        assert_eq!((rig.list.vtable().Close)(rig.list.as_raw()), S_OK);
        assert_eq!((rig.list.Close().unwrap_err().code(), (rig.list.vtable().Close)(rig.list.as_raw())), (E_FAIL, E_FAIL));
        assert_eq!((rig.allocator.vtable().Reset)(rig.allocator.as_raw()), S_OK);
        assert_eq!((rig.list.vtable().Reset)(rig.list.as_raw(), rig.allocator.as_raw(), std::ptr::null_mut()), S_OK);
        assert_eq!(rig.list.Reset(None::<&ID3D12CommandAllocator>, None).unwrap_err().code(), E_INVALIDARG, "no allocator");
        // A list given to a queue while still open is left out (and said); the queue goes on.
        rig.queue.ExecuteCommandLists(&[Some(rig.list.cast().unwrap())]);
        rig.run();
        dev.GetDeviceRemovedReason().unwrap();
        assert_eq!(dev.GetNodeCount(), 1);
        CloseHandle(event).unwrap();
    }
}

#[test]
fn a_descriptor_heap_is_a_table_of_records_a_million_slots_cheap() {
    unsafe {
        let dev = device();
        assert_eq!([0, 1, 2, 3, 4].map(|t| dev.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE(t))), [64, 64, 64, 64, 0]);
        // A shader-visible view heap of the game's size (where the card's limits allow one):
        // made at once, its first and last slots written and read back.
        let many = 1_245_184u32;
        let big = dev.CreateDescriptorHeap::<ID3D12DescriptorHeap>(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: many, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 });
        let (views, slots) = match big {
            Ok(h) => (h, many as usize),
            Err(e) => {
                println!("a shader-visible heap of {many} slots is refused on {} ({e}): a heap that is not shader-visible in its place", dev.card().name());
                (heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, many).0, many as usize)
            }
        };
        let start = views.GetCPUDescriptorHandleForHeapStart();
        // Cheap: of the heap's 76 MiB of records, the system has given almost no page yet.
        extern "C" {
            fn mincore(addr: *mut c_void, len: usize, vec: *mut u8) -> i32;
        }
        let (first_page, pages) = (start.ptr.next_multiple_of(PAGE), (slots * 64 - PAGE) / PAGE);
        let mut present = vec![0u8; pages];
        assert_eq!(mincore(first_page as *mut c_void, pages * PAGE, present.as_mut_ptr()), 0);
        let held = present.iter().filter(|p| **p & 1 != 0).count();
        assert!(held * 100 < pages, "{held} of the heap's {pages} pages are in memory before any slot is written");
        let visible = views.GetDesc().Flags.contains(D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE);
        assert_eq!((views.GetDesc().NumDescriptors, views.GetGPUDescriptorHandleForHeapStart().ptr), (many, if visible { start.ptr as u64 } else { 0 }));
        assert!(crate::descriptors::read(slot(start, slots - 1)).is_some_and(|s| s.kind == 0), "an empty slot");
        assert!(crate::descriptors::read(slot(start, slots)).is_none() && crate::descriptors::read(D3D12_CPU_DESCRIPTOR_HANDLE { ptr: start.ptr + 1 }).is_none(), "past the heap, and between two slots");

        // Views written: each slot's record names its resource and keeps its description.
        let buffer = committed(&dev, D3D12_HEAP_TYPE_DEFAULT, 4096);
        let counter = committed(&dev, D3D12_HEAP_TYPE_DEFAULT, 4096);
        let picture = texture(&dev, &texture_of(8, 8, 1, 1, RGBA8, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_COMMON);
        let srv = D3D12_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT(RGBA8), ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D, Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING, Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, PlaneSlice: 0, ResourceMinLODClamp: 0.5 } } };
        dev.CreateShaderResourceView(&picture, Some(&srv), slot(start, slots - 1));
        let r = crate::descriptors::read(slot(start, slots - 1)).unwrap();
        let kept: D3D12_SHADER_RESOURCE_VIEW_DESC = r.desc().unwrap();
        assert_eq!((r.kind, r.resource(), kept.Format, kept.Shader4ComponentMapping, kept.Anonymous.Texture2D.ResourceMinLODClamp), (crate::descriptors::SRV, picture.number(), DXGI_FORMAT(RGBA8), 5768, 0.5));
        assert!(crate::descriptors::resource(r.resource()).is_some_and(|found| found == picture));
        let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC { Format: DXGI_FORMAT(0), ViewDimension: D3D12_UAV_DIMENSION_BUFFER, Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Buffer: D3D12_BUFFER_UAV { FirstElement: 2, NumElements: 100, StructureByteStride: 16, CounterOffsetInBytes: 64, Flags: D3D12_BUFFER_UAV_FLAG_NONE } } };
        (dev.vtable().CreateUnorderedAccessView)(dev.as_raw(), buffer.as_raw(), counter.as_raw(), &uav, slot(start, 0));
        let r = crate::descriptors::read(slot(start, 0)).unwrap();
        assert_eq!((r.kind, r.resource(), r.counter(), r.desc::<D3D12_UNORDERED_ACCESS_VIEW_DESC>().unwrap().Anonymous.Buffer.NumElements), (crate::descriptors::UAV, buffer.number(), counter.number(), 100));
        let cbv = D3D12_CONSTANT_BUFFER_VIEW_DESC { BufferLocation: buffer.GetGPUVirtualAddress() + 256, SizeInBytes: 512 };
        (dev.vtable().CreateConstantBufferView)(dev.as_raw(), &cbv, slot(start, 1));
        let r = crate::descriptors::read(slot(start, 1)).unwrap();
        assert_eq!((r.kind, r.desc::<D3D12_CONSTANT_BUFFER_VIEW_DESC>()), (crate::descriptors::CBV, Some(cbv)));
        // A view with no description is the resource's default view; one with no resource a null view.
        (dev.vtable().CreateShaderResourceView)(dev.as_raw(), picture.as_raw(), std::ptr::null(), slot(start, 2));
        dev.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&srv), slot(start, 3));
        let (default, null) = (crate::descriptors::read(slot(start, 2)).unwrap(), crate::descriptors::read(slot(start, 3)).unwrap());
        assert_eq!((default.described, default.resource(), null.described, null.resource()), (0, picture.number(), 1, 0));

        // Slots copied: the records go as they are; a range that is not all in heaps of the
        // type named is said, and nothing is copied.
        let (other, other_start) = heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 8);
        dev.CopyDescriptorsSimple(4, slot(other_start, 2), start, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
        assert_eq!((2..6).map(|i| crate::descriptors::read(slot(other_start, i)).unwrap().kind).collect::<Vec<_>>(), [crate::descriptors::UAV, crate::descriptors::CBV, crate::descriptors::SRV, crate::descriptors::SRV]);
        assert_eq!(crate::descriptors::read(slot(other_start, 2)).unwrap().counter(), counter.number());
        dev.CopyDescriptorsSimple(4, slot(other_start, 6), start, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
        dev.CopyDescriptorsSimple(1, slot(other_start, 0), start, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER);
        assert_eq!((crate::descriptors::read(slot(other_start, 6)).unwrap().kind, crate::descriptors::read(slot(other_start, 0)).unwrap().kind), (0, 0), "past the heap's end; of another type");
        assert_eq!(other.GetGPUDescriptorHandleForHeapStart().ptr, 0, "not shader-visible: no handle for a program");

        // A sampler in a sampler heap; a view written into a heap of another type is refused.
        let (_samplers, sampler_start) = heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, 4);
        let sampler = D3D12_SAMPLER_DESC { Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D12_TEXTURE_ADDRESS_MODE_WRAP, AddressV: D3D12_TEXTURE_ADDRESS_MODE_WRAP, AddressW: D3D12_TEXTURE_ADDRESS_MODE_WRAP, MaxAnisotropy: 1, ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER, BorderColor: [0.25, 0.5, 0.75, 1.0], MaxLOD: 12.0, ..Default::default() };
        dev.CreateSampler(&sampler, slot(sampler_start, 3));
        let r = crate::descriptors::read(slot(sampler_start, 3)).unwrap();
        assert_eq!((r.kind, r.sampler()), (crate::descriptors::SAMPLER, sampler));
        dev.CreateSampler(&sampler, slot(other_start, 1));
        dev.CreateShaderResourceView(&picture, None, slot(sampler_start, 0));
        assert_eq!((crate::descriptors::read(slot(other_start, 1)).unwrap().kind, crate::descriptors::read(slot(sampler_start, 0)).unwrap().kind), (0, 0));

        // A view outlives its resource as a record whose resource is found gone, never as another's.
        let gone = picture.number();
        drop(picture);
        assert!(crate::descriptors::resource(gone).is_none() && crate::descriptors::read(slot(start, 2)).unwrap().resource() == gone);
        // A heap that is gone holds no slot any more.
        drop(other);
        assert!(crate::descriptors::read(other_start).is_none());
        // What is no heap Direct3D makes.
        let refused = |ty: i32, n: u32, flags| dev.CreateDescriptorHeap::<ID3D12DescriptorHeap>(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE(ty), NumDescriptors: n, Flags: flags, NodeMask: 0 }).unwrap_err().code();
        assert_eq!((refused(0, 0, D3D12_DESCRIPTOR_HEAP_FLAG_NONE), refused(7, 4, D3D12_DESCRIPTOR_HEAP_FLAG_NONE), refused(2, 4, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE)), (E_INVALIDARG, E_INVALIDARG, E_INVALIDARG));
        assert_eq!(dev.CreateDescriptorHeap::<ID3D12DescriptorHeap>(std::ptr::null()).unwrap_err().code(), E_INVALIDARG);
    }
}

/// A view's Vulkan descriptor is made once and goes with its copies: made at its create into a
/// heap that is not shader-visible (with the resource the caller hands), copied from there into one
/// that is, again and through other heaps, it is the one made at the create; a new record drops
/// it; a view whose resource is gone is never written from it.
#[test]
fn a_views_vulkan_descriptor_is_made_once_and_goes_with_its_copies() {
    unsafe {
        let dev = device();
        let ty = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let (_cpu, cpu) = heap_of(&dev, ty, 4);
        let Ok(visible) = dev.CreateDescriptorHeap::<ID3D12DescriptorHeap>(&D3D12_DESCRIPTOR_HEAP_DESC { Type: ty, NumDescriptors: 4, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 }) else {
            return println!("skipped: {} makes no shader-visible heap", dev.card().name());
        };
        let vis = visible.GetCPUDescriptorHandleForHeapStart();
        let picture = texture(&dev, &texture_of(8, 8, 1, 1, RGBA8, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COMMON);
        dev.CreateShaderResourceView(&picture, None, slot(cpu, 0));
        let first = crate::descriptors::made_at(slot(cpu, 0)).expect("made at the create, and kept at the record");
        dev.CopyDescriptorsSimple(1, slot(vis, 0), slot(cpu, 0), ty);
        assert_eq!(crate::descriptors::made_at(slot(cpu, 0)), Some(first), "the copy into a set takes it as it is");
        assert!(matches!(first, crate::views::Descriptor::Image(..)));
        assert_eq!(crate::descriptors::made_at(slot(vis, 0)), Some(first));
        dev.CopyDescriptorsSimple(1, slot(cpu, 1), slot(cpu, 0), ty);
        assert_eq!(crate::descriptors::made_at(slot(cpu, 1)), Some(first), "carried by a copy between heaps no program reads");
        dev.CopyDescriptorsSimple(1, slot(vis, 1), slot(cpu, 1), ty);
        assert_eq!(crate::descriptors::made_at(slot(vis, 1)), Some(first));
        // A new record drops what the old one made.
        dev.CreateShaderResourceView(None::<&ID3D12Resource>, None, slot(cpu, 1));
        assert!(matches!(crate::descriptors::made_at(slot(cpu, 1)), Some(crate::views::Descriptor::Null(_))), "the new record's own: {:?}", crate::descriptors::made_at(slot(cpu, 1)));
        // A sampler's too is kept (it names no resource).
        let (_samplers, s_cpu) = heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, 2);
        if let Ok(s_vis) = dev.CreateDescriptorHeap::<ID3D12DescriptorHeap>(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, NumDescriptors: 2, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 }) {
            let sampler = D3D12_SAMPLER_DESC { Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D12_TEXTURE_ADDRESS_MODE_WRAP, AddressV: D3D12_TEXTURE_ADDRESS_MODE_WRAP, AddressW: D3D12_TEXTURE_ADDRESS_MODE_WRAP, MaxAnisotropy: 1, MaxLOD: 4.0, ..Default::default() };
            dev.CreateSampler(&sampler, slot(s_cpu, 0));
            dev.CopyDescriptorsSimple(1, s_vis.GetCPUDescriptorHandleForHeapStart(), slot(s_cpu, 0), D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER);
            assert!(matches!(crate::descriptors::made_at(slot(s_cpu, 0)), Some(crate::views::Descriptor::Sampler(_))));
            assert!(crate::descriptors::usable(slot(s_cpu, 0)));
        }
        // The resource gone: its records are no longer written from what they made.
        assert!(crate::descriptors::usable(slot(cpu, 0)));
        drop(picture);
        assert!(!crate::descriptors::usable(slot(cpu, 0)) && !crate::descriptors::usable(slot(vis, 0)));
        dev.CopyDescriptorsSimple(1, slot(vis, 2), slot(cpu, 0), ty);
    }
}

/// Copies out of a reserved texture none of whose tiles is mapped (to a buffer, and to another
/// texture) read zeros and the card goes on, as reads of NULL tiles do in Direct3D: level 0
/// and the mip tail.
#[test]
fn a_copy_out_of_a_reserved_textures_unmapped_tiles_reads_zero_and_the_card_goes_on() {
    unsafe {
        let dev = device();
        if !dev.card().sparse() {
            return println!("skipped: {} binds no sparse memory", dev.card().name());
        }
        for (w, format, what) in [(256u64, RGBA8, "RGBA8"), (1024, 71, "BC1"), (512, 41, "R32_FLOAT")] {
            let desc = D3D12_RESOURCE_DESC { Layout: D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE, ..texture_of(w, w as u32, 1, 0, format, D3D12_RESOURCE_FLAG_NONE) };
            let mut r: Option<ID3D12Resource> = None;
            dev.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COPY_SOURCE, None, &mut r).unwrap();
            let reserved = r.unwrap();
            let levels = reserved.GetDesc().MipLevels as u32;
            let mut rig = Rig::new(&dev);
            let t = std::time::Instant::now();
            for sub in [0, levels - 1] {
                let (got, _) = rig.read(&reserved, sub, D3D12_RESOURCE_STATE_COPY_SOURCE);
                dev.GetDeviceRemovedReason().unwrap_or_else(|e| panic!("on {}, {what} level {sub} to a buffer: the card was lost ({}) after {:?}", dev.card().name(), e.message(), t.elapsed()));
                assert!(got.iter().all(|&b| b == 0), "{what} level {sub}: an unmapped tile copies out as zeros");
            }
            // To another texture, whole.
            let other = texture(&dev, &D3D12_RESOURCE_DESC { Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN, ..reserved.GetDesc() }, D3D12_RESOURCE_STATE_COPY_DEST);
            rig.list.CopyResource(&other, &reserved);
            rig.run();
            dev.GetDeviceRemovedReason().unwrap_or_else(|e| panic!("on {}, {what} to a texture: the card was lost ({})", dev.card().name(), e.message()));
            assert!(t.elapsed() < std::time::Duration::from_secs(2), "{what}: no queue reset: {:?}", t.elapsed());
        }
    }
}

/// A queue's Wait for another queue's Signal holds the card's work, not a processor thread:
/// queue B is given its Wait (and the list after it) before queue A is given the list that
/// writes the buffer and the Signal; B's list reads what A's wrote. A Wait for the processor's
/// own Signal of the fence holds likewise, and lets go at that Signal.
#[test]
fn a_list_waiting_for_another_queues_signal_reads_what_that_queue_wrote() {
    unsafe {
        let dev = device();
        let (a, mut b) = (Rig::new(&dev), Rig::new(&dev));
        let f: ID3D12Fence = dev.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let waits0 = crate::work::WAITS_ON_CARD.load(std::sync::atomic::Ordering::Relaxed);
        let source = committed(&dev, D3D12_HEAP_TYPE_UPLOAD, 4096);
        let mut p = std::ptr::null_mut();
        source.Map(0, None, Some(&mut p)).unwrap();
        for i in 0..1024u32 {
            *(p as *mut u32).add(i as usize) = i * 3 + 1;
        }
        let mid: ID3D12Resource = {
            let mut r: Option<ID3D12Resource> = None;
            dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &buffer_of(4096, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COMMON, None, &mut r).unwrap();
            r.unwrap()
        };
        let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 4096);
        // B first: wait for 1, then copy the middle buffer out.
        b.queue.Wait(&f, 1).unwrap();
        b.list.CopyBufferRegion(&back, 0, &mid, 0, 4096);
        b.list.Close().unwrap();
        b.queue.ExecuteCommandLists(&[Some(b.list.cast().unwrap())]);
        b.signalled += 1;
        b.queue.Signal(&b.fence, b.signalled).unwrap();
        // Then A: write the middle buffer, signal 1.
        a.list.CopyBufferRegion(&mid, 0, &source, 0, 4096);
        a.list.Close().unwrap();
        a.queue.ExecuteCommandLists(&[Some(a.list.cast().unwrap())]);
        a.queue.Signal(&f, 1).unwrap();
        b.fence.SetEventOnCompletion(b.signalled, b.event).unwrap();
        assert_eq!(WaitForSingleObject(b.event, 30_000), WAIT_OBJECT_0, "B ran after A's signal");
        dev.GetDeviceRemovedReason().unwrap();
        let mut q = std::ptr::null_mut();
        back.Map(0, None, Some(&mut q)).unwrap();
        assert!((0..1024u32).all(|i| *(q as *const u32).add(i as usize) == i * 3 + 1), "B read what A wrote");
        assert!(crate::work::WAITS_ON_CARD.load(std::sync::atomic::Ordering::Relaxed) > waits0, "the wait was the card's (Vulkan 1.2: timeline semaphores)");
        // A wait for the processor's signal: B's next list runs once the processor signals 2.
        b.allocator.Reset().unwrap();
        b.list.Reset(&b.allocator, None).unwrap();
        b.queue.Wait(&f, 2).unwrap();
        b.list.CopyBufferRegion(&back, 0, &source, 0, 16);
        b.list.Close().unwrap();
        b.queue.ExecuteCommandLists(&[Some(b.list.cast().unwrap())]);
        b.signalled += 1;
        b.queue.Signal(&b.fence, b.signalled).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(b.fence.GetCompletedValue() < b.signalled, "held until the processor's signal");
        f.Signal(2).unwrap();
        b.fence.SetEventOnCompletion(b.signalled, b.event).unwrap();
        assert_eq!(WaitForSingleObject(b.event, 30_000), WAIT_OBJECT_0, "let go at the processor's signal");
        assert_eq!(f.GetCompletedValue(), 2);
        dev.GetDeviceRemovedReason().unwrap();
    }
}

/// A resource let go while a list that reads it is still to run (held on its queue behind a
/// Wait) keeps its card objects until the list has run and its allocator is reset: the list
/// copies what it held, and only then do they go.
#[test]
fn a_resource_let_go_before_its_list_has_run_stays_on_the_card_until_it_has() {
    unsafe {
        let dev = device();
        let mut rig = Rig::new(&dev);
        let gate: ID3D12Fence = dev.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let source = committed(&dev, D3D12_HEAP_TYPE_UPLOAD, 4096);
        let mut p = std::ptr::null_mut();
        source.Map(0, None, Some(&mut p)).unwrap();
        for i in 0..1024u32 {
            *(p as *mut u32).add(i as usize) = i ^ 0xa5a5_0000;
        }
        let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 4096);
        rig.queue.Wait(&gate, 1).unwrap();
        rig.list.CopyBufferRegion(&back, 0, &source, 0, 4096);
        rig.list.Close().unwrap();
        rig.queue.ExecuteCommandLists(&[Some(rig.list.cast().unwrap())]);
        let released = crate::work::RELEASED_AFTER_CARD.load(std::sync::atomic::Ordering::Relaxed);
        let gpu = source.GetGPUVirtualAddress();
        drop(source);
        assert!(crate::card::holder_of(gpu).contains("is in the live buffer"), "kept while its list waits: {}", crate::card::holder_of(gpu));
        gate.Signal(1).unwrap();
        rig.signalled += 1;
        rig.queue.Signal(&rig.fence, rig.signalled).unwrap();
        rig.fence.SetEventOnCompletion(rig.signalled, rig.event).unwrap();
        assert_eq!(WaitForSingleObject(rig.event, 30_000), WAIT_OBJECT_0);
        dev.GetDeviceRemovedReason().unwrap();
        let mut q = std::ptr::null_mut();
        back.Map(0, None, Some(&mut q)).unwrap();
        assert!((0..1024u32).all(|i| *(q as *const u32).add(i as usize) == i ^ 0xa5a5_0000), "the list read what the resource held");
        // Gone once the list has run and its allocator is reset (it held what its lists named;
        // then on the releases' thread: looked at for a moment).
        assert!(crate::card::holder_of(gpu).contains("is in the live buffer"), "held by the allocator whose list named it");
        rig.allocator.Reset().unwrap();
        let t = std::time::Instant::now();
        while crate::card::holder_of(gpu).contains("is in the live buffer") && t.elapsed() < std::time::Duration::from_secs(5) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(!crate::card::holder_of(gpu).contains("is in the live buffer"), "let go after its list ran");
        assert!(crate::work::RELEASED_AFTER_CARD.load(std::sync::atomic::Ordering::Relaxed) > released);
    }
}

#[test]
fn a_swap_chain_shows_a_cleared_buffer_on_a_window_or_says_why_it_cannot() {
    use crate::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    unsafe {
        let dev = device();
        let mut rig = Rig::new(&dev);
        let factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
        let class = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("facade-test-swap-chain"), ..Default::default() };
        assert_ne!(RegisterClassW(&class), 0);
        assert_eq!((RegisterClassW(&class), GetLastError().0), (0, 1410), "a class is registered once");
        let desc = DXGI_SWAP_CHAIN_DESC1 { Width: 96, Height: 64, Format: DXGI_FORMAT(RGBA8), SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD, AlphaMode: Common::DXGI_ALPHA_MODE_IGNORE, Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32, ..Default::default() };
        // No window: no swap chain.
        assert_eq!(factory.CreateSwapChainForHwnd(&rig.queue, HWND(0x7777 as _), &desc, None, None).unwrap_err().code(), E_INVALIDARG);
        let made = CreateWindowExW(WINDOW_EX_STYLE(0), w!("facade-test-swap-chain"), w!("facade swap chain test"), WS_OVERLAPPEDWINDOW, 0, 0, 320, 200, None, None, None, None);
        let hwnd = match made {
            Ok(h) => h,
            Err(e) => {
                // With no display the window is refused as Windows refuses one where there is no desktop.
                assert!(win::window::display_available().is_err(), "{e}");
                assert_eq!(e.code(), HRESULT::from_win32(1459));
                println!("skipped: no window can be made here ({})", win::window::display_available().unwrap_err());
                return;
            }
        };
        // The window is the calling thread's, with the style it was made with.
        unsafe extern "system" fn collect(h: HWND, out: LPARAM) -> BOOL {
            unsafe { (*(out.0 as *mut Vec<isize>)).push(h.0 as isize) };
            true.into()
        }
        let mut mine = Vec::<isize>::new();
        assert!(EnumThreadWindows(GetCurrentThreadId(), Some(collect), LPARAM(&mut mine as *mut _ as isize)).as_bool());
        assert_eq!((mine, GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0), (vec![hwnd.0 as isize], WS_CAPTION.0));
        // What is no swap chain DXGI's flip model makes; and a device that is no queue.
        assert_eq!(factory.CreateSwapChainForHwnd(&rig.queue, hwnd, &DXGI_SWAP_CHAIN_DESC1 { BufferCount: 1, ..desc }, None, None).unwrap_err().code(), E_INVALIDARG);
        assert_eq!(factory.CreateSwapChainForHwnd(&rig.queue, hwnd, &DXGI_SWAP_CHAIN_DESC1 { Format: DXGI_FORMAT(29), ..desc }, None, None).unwrap_err().code(), E_INVALIDARG);
        assert_eq!(factory.CreateSwapChainForHwnd(&dev, hwnd, &desc, None, None).unwrap_err().code(), E_INVALIDARG);
        let full = DXGI_SWAP_CHAIN_FULLSCREEN_DESC::default();
        assert_eq!(factory.CreateSwapChainForHwnd(&rig.queue, hwnd, &desc, Some(&full), None).unwrap_err().code(), E_NOTIMPL, "full screen is not yet written");
        if !dev.card().shows() {
            let e = factory.CreateSwapChainForHwnd(&rig.queue, hwnd, &desc, None, None).unwrap_err();
            assert_eq!(e.code(), HRESULT(0x887A_0004u32 as i32));
            println!("skipped: {e}");
            win::window::DestroyWindow(hwnd.0 as isize);
            return;
        }
        let swap: IDXGISwapChain3 = factory.CreateSwapChainForHwnd(&rig.queue, hwnd, &desc, None, None).unwrap().cast().unwrap();
        factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER).unwrap();
        assert_eq!(factory.MakeWindowAssociation(HWND(0x7777 as _), DXGI_MWA_NO_ALT_ENTER).unwrap_err().code(), E_INVALIDARG);
        // The frame-latency event is set to begin with: the first frame may start.
        let waitable = swap.GetFrameLatencyWaitableObject();
        assert!(!waitable.is_invalid());
        assert_eq!((WaitForSingleObject(waitable, 0), WaitForSingleObject(waitable, 0)), (WAIT_OBJECT_0, WAIT_TIMEOUT));
        assert_eq!((swap.GetCurrentBackBufferIndex(), swap.GetLastPresentCount().unwrap()), (0, 0));
        assert_eq!(swap.GetBuffer::<ID3D12Resource>(2).unwrap_err().code(), HRESULT(0x887A_0001u32 as i32));
        assert_eq!(swap.GetFrameStatistics(&mut DXGI_FRAME_STATISTICS::default()).unwrap_err().code(), E_NOTIMPL);
        let (_views, views) = heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 1);
        let chain = match &swap.0.kind {
            crate::object::Kind::SwapChain { chain } => chain,
            _ => unreachable!(),
        };

        // Two frames, each cleared to a colour of its own in the buffer DXGI names, shown,
        // and the window's picture read as it is handed over: every texel is the colour.
        for (frame, (colour, bytes)) in [([1.0f32, 0.5, 0.0, 1.0], [255u8, 128, 0, 255]), ([0.0, 1.0, 0.0, 1.0], [0, 255, 0, 255])].into_iter().enumerate() {
            let index = swap.GetCurrentBackBufferIndex();
            assert_eq!(index, frame as u32 % 2);
            let back: ID3D12Resource = swap.GetBuffer(index).unwrap();
            assert_eq!((back.GetDesc().Width, back.GetDesc().Height, back.GetDesc().Format), (96, 64, DXGI_FORMAT(RGBA8)));
            dev.CreateRenderTargetView(&back, None, views);
            rig.list.ResourceBarrier(&[transition(&back, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
            rig.list.ClearRenderTargetView(views, &colour, None);
            rig.list.ResourceBarrier(&[transition(&back, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_PRESENT)]);
            rig.list.Close().unwrap();
            rig.queue.ExecuteCommandLists(&[Some(rig.list.cast().unwrap())]);
            if frame == 1 {
                // The second frame shows the buffer's top left quarter, stretched over the window.
                swap.cast::<IDXGISwapChain2>().unwrap().SetSourceSize(48, 32).unwrap();
            }
            chain.capture_next();
            // Shown straight after the lists were handed over: the present follows them on the queue.
            assert_eq!(swap.Present(1, DXGI_PRESENT(0)), S_OK);
            assert_eq!((swap.GetLastPresentCount().unwrap(), WaitForSingleObject(waitable, 5000)), (frame as u32 + 1, WAIT_OBJECT_0));
            match chain.captured() {
                Some(c) => {
                    // The window's picture is in the surface's own format: red and blue may be swapped.
                    let want = if matches!(c.format, vk::ash::vk::Format::B8G8R8A8_UNORM | vk::ash::vk::Format::B8G8R8A8_SRGB) { [bytes[2], bytes[1], bytes[0], bytes[3]] } else { bytes };
                    assert!(c.width > 0 && c.height > 0 && c.bytes.len() == (c.width * c.height * 4) as usize);
                    assert!(c.bytes.chunks_exact(4).all(|p| p[..3] == want[..3]), "frame {frame} on {} ({}x{} {:?}): {:?}", dev.card().name(), c.width, c.height, c.format, &c.bytes[..4]);
                }
                None => println!("the window's surface on {} gives no picture to read back: frame {frame} was shown, not checked", dev.card().name()),
            }
            rig.signalled += 1;
            rig.queue.Signal(&rig.fence, rig.signalled).unwrap();
            rig.fence.SetEventOnCompletion(rig.signalled, rig.event).unwrap();
            assert_eq!(WaitForSingleObject(rig.event, 30_000), WAIT_OBJECT_0);
            rig.allocator.Reset().unwrap();
            rig.list.Reset(&rig.allocator, None).unwrap();
        }
        let (mut w, mut h) = (0, 0);
        swap.cast::<IDXGISwapChain2>().unwrap().GetSourceSize(&mut w, &mut h).unwrap();
        assert_eq!((w, h, swap.cast::<IDXGISwapChain2>().unwrap().SetSourceSize(97, 1).unwrap_err().code()), (48, 32, E_INVALIDARG));
        // Paced by the refresh so far: FIFO, which every surface offers.
        use vk::ash::vk::PresentModeKHR as M;
        let (mode, offered) = chain.mode().unwrap();
        assert!(mode == M::FIFO && offered.contains(&M::FIFO), "{mode:?} of {offered:?}");
        // Without waiting for the refresh, where the surface can: shown all the same, by a
        // chain made anew in the mode the interval takes.
        assert_eq!(swap.Present(0, DXGI_PRESENT(0)), S_OK);
        assert_eq!(swap.GetCurrentBackBufferIndex(), 1);
        assert_eq!(Some(chain.mode().unwrap().0), vk::Pacing::Interval { wait: false }.mode(&offered).ok());
        dev.GetDeviceRemovedReason().unwrap();
        // The swap chain goes before its window does; the window is closed.
        drop(swap);
        assert_eq!(win::window::DestroyWindow(hwnd.0 as isize), 1);
        assert_eq!(GetWindowLongW(hwnd, GWL_STYLE), 0);
    }
}

#[test]
fn a_hundred_frames_are_cleared_and_presented_each_after_its_frame_latency_wait() {
    use crate::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    unsafe {
        let dev = device();
        let mut rig = Rig::new(&dev);
        let factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
        let class = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("facade-test-hundred-frames"), ..Default::default() };
        RegisterClassW(&class);
        let hwnd = match CreateWindowExW(WINDOW_EX_STYLE(0), w!("facade-test-hundred-frames"), w!("facade hundred frames"), WS_OVERLAPPEDWINDOW, 0, 0, 160, 120, None, None, None, None) {
            Ok(h) => {
                // Shown, as a game's window is (a surface of a window never mapped shows nothing).
                win::window::ShowWindow(h.0 as isize, 5);
                h
            }
            Err(_) => {
                println!("skipped: no window can be made here ({})", win::window::display_available().unwrap_err());
                return;
            }
        };
        if !dev.card().shows() {
            println!("skipped: {} cannot show on a window", dev.card().name());
            win::window::DestroyWindow(hwnd.0 as isize);
            return;
        }
        let desc = DXGI_SWAP_CHAIN_DESC1 { Width: 64, Height: 48, Format: DXGI_FORMAT(RGBA8), SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 3, Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD, AlphaMode: Common::DXGI_ALPHA_MODE_IGNORE, Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32, ..Default::default() };
        let swap: IDXGISwapChain3 = factory.CreateSwapChainForHwnd(&rig.queue, hwnd, &desc, None, None).unwrap().cast().unwrap();
        let waitable = swap.GetFrameLatencyWaitableObject();
        let (_views, views) = heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 1);
        let chain = match &swap.0.kind {
            crate::object::Kind::SwapChain { chain } => chain,
            _ => unreachable!(),
        };
        let started = std::time::Instant::now();
        for frame in 0..100u32 {
            // The frame starts only once the last one was handed over, and takes that one turn.
            assert_eq!(WaitForSingleObject(waitable, 5000), WAIT_OBJECT_0, "frame {frame} may start");
            assert_eq!(WaitForSingleObject(waitable, 0), WAIT_TIMEOUT, "frame {frame}: one frame in flight at most");
            let index = swap.GetCurrentBackBufferIndex();
            assert_eq!(index, frame % 3);
            let back: ID3D12Resource = swap.GetBuffer(index).unwrap();
            dev.CreateRenderTargetView(&back, None, views);
            let level = (frame * 2 + 1) as f32 / 255.0;
            rig.list.ResourceBarrier(&[transition(&back, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
            rig.list.ClearRenderTargetView(views, &[level, 0.0, 1.0 - level, 1.0], None);
            rig.list.ResourceBarrier(&[transition(&back, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_PRESENT)]);
            rig.list.Close().unwrap();
            rig.queue.ExecuteCommandLists(&[Some(rig.list.cast().unwrap())]);
            if frame == 99 {
                chain.capture_next();
            }
            // Shown without waiting for the display's refresh: the loop's pace is the card's.
            assert_eq!(swap.Present(0, DXGI_PRESENT(0)), S_OK);
            assert_eq!(swap.GetLastPresentCount().unwrap(), frame + 1);
            rig.signalled += 1;
            rig.queue.Signal(&rig.fence, rig.signalled).unwrap();
            rig.fence.SetEventOnCompletion(rig.signalled, rig.event).unwrap();
            assert_eq!(WaitForSingleObject(rig.event, 30_000), WAIT_OBJECT_0);
            rig.allocator.Reset().unwrap();
            rig.list.Reset(&rig.allocator, None).unwrap();
        }
        let took = started.elapsed();
        println!("100 frames on {} in {took:?} ({:.0} a second)", dev.card().name(), 100.0 / took.as_secs_f64());
        // The last frame's picture as it was handed over: frame 99's colour everywhere.
        match chain.captured() {
            Some(c) => {
                let want = [199u8, 0, 56];
                let want = if matches!(c.format, vk::ash::vk::Format::B8G8R8A8_UNORM | vk::ash::vk::Format::B8G8R8A8_SRGB) { [want[2], want[1], want[0]] } else { want };
                assert!(c.bytes.chunks_exact(4).all(|p| p[..3] == want), "{:?}", &c.bytes[..4]);
            }
            None => println!("the window's surface on {} gives no picture to read back: the frames were shown, not checked", dev.card().name()),
        }
        // A few frames in refresh order (sync interval 1), timed: the display's own pace (the
        // first ones fill the chain's pictures and come at once).
        let started = std::time::Instant::now();
        for _ in 0..3 {
            assert_eq!(WaitForSingleObject(waitable, 5000), WAIT_OBJECT_0);
            assert_eq!(swap.Present(1, DXGI_PRESENT(0)), S_OK);
        }
        println!("3 frames in refresh order in {:?}", started.elapsed());
        dev.GetDeviceRemovedReason().unwrap();
        drop(swap);
        assert_eq!(win::window::DestroyWindow(hwnd.0 as isize), 1);
    }
}

#[test]
fn an_allocator_reset_while_the_card_still_runs_its_list_waits_for_the_card_and_is_counted() {
    unsafe {
        let dev = device();
        let mut rig = Rig::new(&dev);
        let gate = dev.CreateFence::<ID3D12Fence>(0, D3D12_FENCE_FLAG_NONE).unwrap();
        // The queue is held behind a fence nobody has signalled yet, so the list given after it
        // cannot have been run when the allocator is reset.
        rig.queue.Wait(&gate, 1).unwrap();
        rig.list.Close().unwrap();
        rig.queue.ExecuteCommandLists(&[Some(rig.list.cast().unwrap())]);
        rig.queue.Signal(&rig.fence, 1).unwrap();
        let before = crate::work::early_resets();
        let opener = gate.clone();
        let opened = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            opener.Signal(1).unwrap();
            std::time::Instant::now()
        });
        // The reset is let through only once the card has run the list (Vulkan forbids a pool
        // reset with a buffer pending): after the gate opened, with the run's fence at 1.
        rig.allocator.Reset().unwrap();
        let reset_at = std::time::Instant::now();
        let opened_at = opened.join().unwrap();
        assert!(reset_at >= opened_at, "the reset did not wait for the card");
        assert!(crate::work::early_resets() > before);
        rig.fence.SetEventOnCompletion(1, rig.event).unwrap();
        assert_eq!(WaitForSingleObject(rig.event, 30_000), WAIT_OBJECT_0);
        // A reset after the fence is passed waits for nothing; the list records anew.
        let counted = crate::work::early_resets();
        rig.allocator.Reset().unwrap();
        rig.list.Reset(&rig.allocator, None).unwrap();
        rig.signalled = 1;
        rig.run();
        assert_eq!(crate::work::early_resets(), counted, "a reset after the card was done is not counted");
        dev.GetDeviceRemovedReason().unwrap();
    }
}

#[test]
fn a_reserved_buffer_reads_its_mapped_tiles_from_the_heap_and_zeros_elsewhere() {
    unsafe {
        let dev = device();
        if !dev.card().sparse() {
            return println!("skipped: {} binds no sparse memory", dev.card().name());
        }
        let mut rig = Rig::new(&dev);
        const TILE: u64 = 0x1_0000;
        let mut r: Option<ID3D12Resource> = None;
        dev.CreateReservedResource(&D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: 4 * TILE, Height: 1, DepthOrArraySize: 1, MipLevels: 1, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ..Default::default() }, D3D12_RESOURCE_STATE_COMMON, None, &mut r).unwrap();
        let reserved = r.unwrap();
        assert!(reserved.GetGPUVirtualAddress() != 0, "a reserved buffer has a card address of its own");
        let (mut tiles, mut packed, mut shape, mut n, mut sub) = (0u32, D3D12_PACKED_MIP_INFO::default(), D3D12_TILE_SHAPE::default(), 1u32, D3D12_SUBRESOURCE_TILING::default());
        dev.GetResourceTiling(&reserved, Some(&mut tiles), Some(&mut packed), Some(&mut shape), Some(&mut n), 0, &mut sub);
        assert_eq!((tiles, packed.NumPackedMips, shape.WidthInTexels, n, sub.WidthInTiles), (4, 0, 0x1_0000, 1, 4));
        // Tiles 1 and 3 mapped to tiles 2 and 0 of a heap (one range each, by flags NONE);
        // the bytes come from an upload buffer by copies, and go back to a read-back one.
        let mut heap: Option<ID3D12Heap> = None;
        dev.CreateHeap(&D3D12_HEAP_DESC { SizeInBytes: 4 * TILE, Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, Alignment: 0, Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS }, &mut heap).unwrap();
        let heap = heap.unwrap();
        let starts = [D3D12_TILED_RESOURCE_COORDINATE { X: 1, ..Default::default() }, D3D12_TILED_RESOURCE_COORDINATE { X: 3, ..Default::default() }];
        let sizes = [D3D12_TILE_REGION_SIZE { NumTiles: 1, ..Default::default() }; 2];
        let (offsets, counts) = ([2u32, 0], [1u32, 1]);
        rig.queue.UpdateTileMappings(&reserved, 2, Some(starts.as_ptr()), Some(sizes.as_ptr()), &heap, 2, None, Some(offsets.as_ptr()), Some(counts.as_ptr()), D3D12_TILE_MAPPING_FLAG_NONE);
        let up = committed(&dev, D3D12_HEAP_TYPE_UPLOAD, 4 * TILE);
        let mut p = std::ptr::null_mut();
        up.Map(0, None, Some(&mut p)).unwrap();
        for i in 0..(4 * TILE) as usize {
            *(p as *mut u8).add(i) = (i / 997) as u8 ^ 0x5a;
        }
        rig.list.CopyBufferRegion(&reserved, 0, &up, 0, 4 * TILE);
        let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 4 * TILE);
        rig.list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() }]);
        rig.list.CopyBufferRegion(&back, 0, &reserved, 0, 4 * TILE);
        rig.run();
        let mut q = std::ptr::null_mut();
        back.Map(0, None, Some(&mut q)).unwrap();
        let b = std::slice::from_raw_parts(q as *const u8, (4 * TILE) as usize);
        let want = |i: usize| (i / 997) as u8 ^ 0x5a;
        let mapped = |t: usize| (t * TILE as usize..(t + 1) * TILE as usize).all(|i| b[i] == want(i));
        let zero = |t: usize| b[t * TILE as usize..(t + 1) * TILE as usize].iter().all(|&v| v == 0);
        assert!(mapped(1) && mapped(3), "the mapped tiles hold what was copied in");
        assert!(zero(0) && zero(2), "an unmapped tile reads zeros and keeps nothing written");
        // All of it unmapped (no regions or ranges named: the whole resource, flag NULL); then
        // what is read back is zeros again.
        let null = D3D12_TILE_RANGE_FLAG_NULL;
        rig.queue.UpdateTileMappings(&reserved, 1, None, None, None::<&ID3D12Heap>, 1, Some(&null), None, None, D3D12_TILE_MAPPING_FLAG_NONE);
        rig.list.CopyBufferRegion(&back, 0, &reserved, 0, 4 * TILE);
        rig.run();
        let b = std::slice::from_raw_parts(q as *const u8, (4 * TILE) as usize);
        assert!(b.iter().all(|&v| v == 0));
        dev.GetDeviceRemovedReason().unwrap();
    }
}

/// A reserved buffer over the process's own memory (a heap opened at its address, the slow form
/// of the memory crate's homes) with one tile moved onto the card's memory, as the memory crate
/// keeps a shadow of a game region: the card reads the processor's bytes through the tiles left
/// there and the card heap's through the moved one, under the one card address; what the card
/// writes into the moved tile stays in card memory and leaves the processor's page as it was.
#[test]
fn a_reserved_buffer_over_processor_memory_reads_it_and_a_tile_moved_to_card_memory_reads_the_card() {
    unsafe {
        let dev = device();
        if !dev.card().sparse() {
            return println!("skipped: {} binds no sparse memory", dev.card().name());
        }
        let mut rig = Rig::new(&dev);
        const TILE: u64 = 0x1_0000;
        let len = 4 * TILE as usize;
        let at = VirtualAlloc(None, len, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) as usize;
        let pc = |i: usize| (i / 509) as u8 ^ 0x3c;
        for i in 0..len {
            *((at + i) as *mut u8) = pc(i);
        }
        let opened = dev.cast::<ID3D12Device3>().unwrap().OpenExistingHeapFromAddress::<ID3D12Heap>(at as _).unwrap();
        let mut r: Option<ID3D12Resource> = None;
        dev.CreateReservedResource(&buffer_of(len as u64, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_COMMON, None, &mut r).unwrap();
        let reserved = r.unwrap();
        // Every tile onto the processor's memory, tile for tile.
        rig.queue.UpdateTileMappings(&reserved, 1, None, None, &opened, 1, None, Some(&0), Some(&4), D3D12_TILE_MAPPING_FLAG_NONE);
        let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, len as u64);
        rig.list.CopyBufferRegion(&back, 0, &reserved, 0, len as u64);
        rig.run();
        let mut q = std::ptr::null_mut();
        back.Map(0, None, Some(&mut q)).unwrap();
        let b = |i: usize| *(q as *const u8).add(i);
        assert!((0..len).all(|i| b(i) == pc(i)), "the card reads the processor's bytes through the reserved buffer");
        // Tile 2 onto a card heap the processor can write, its bytes made the processor's first.
        let mut heap: Option<ID3D12Heap> = None;
        let ty = if dev.card().placed_alignment().is_some() { D3D12_HEAP_TYPE_GPU_UPLOAD } else { D3D12_HEAP_TYPE_UPLOAD };
        dev.CreateHeap(&D3D12_HEAP_DESC { SizeInBytes: TILE, Properties: D3D12_HEAP_PROPERTIES { Type: ty, ..Default::default() }, Alignment: 0, Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS }, &mut heap).unwrap();
        let heap = heap.unwrap();
        let mut w: Option<ID3D12Resource> = None;
        dev.CreatePlacedResource(&heap, 0, &buffer_of(TILE, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COMMON, None, &mut w).unwrap();
        let window = w.unwrap();
        let mut p = std::ptr::null_mut();
        window.Map(0, None, Some(&mut p)).unwrap();
        std::ptr::copy_nonoverlapping((at + 2 * TILE as usize) as *const u8, p as *mut u8, TILE as usize);
        let start = D3D12_TILED_RESOURCE_COORDINATE { X: 2, ..Default::default() };
        let size = D3D12_TILE_REGION_SIZE { NumTiles: 1, ..Default::default() };
        rig.queue.UpdateTileMappings(&reserved, 1, Some(&start), Some(&size), &heap, 1, None, Some(&0), Some(&1), D3D12_TILE_MAPPING_FLAG_NONE);
        // The processor writes its page of tile 2 and of tile 1; the card writes a word of tile 2.
        *((at + 2 * TILE as usize) as *mut u32) = 0x1111_1111;
        *((at + TILE as usize) as *mut u32) = 0x2222_2222;
        *((p as usize + 8) as *mut u32) = 0x3333_3333;
        let up = committed(&dev, D3D12_HEAP_TYPE_UPLOAD, 4);
        let mut u = std::ptr::null_mut();
        up.Map(0, None, Some(&mut u)).unwrap();
        *(u as *mut u32) = 0x4444_4444;
        rig.list.CopyBufferRegion(&reserved, 2 * TILE + 16, &up, 0, 4);
        rig.list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() }]);
        rig.list.CopyBufferRegion(&back, 0, &reserved, 0, len as u64);
        rig.run();
        let word = |i: usize| *(q as *const u32).add(i / 4);
        assert_eq!(word(TILE as usize), 0x2222_2222, "a tile left on the processor's memory sees its writes");
        assert_eq!(word(2 * TILE as usize), pc(2 * TILE as usize) as u32 * 0x0101_0101, "the moved tile does not see the processor's page");
        assert_eq!((word(2 * TILE as usize + 8), word(2 * TILE as usize + 16)), (0x3333_3333, 0x4444_4444), "the moved tile is the card heap's bytes");
        assert_eq!(*((at + 2 * TILE as usize + 16) as *const u32), pc(2 * TILE as usize + 16) as u32 * 0x0101_0101, "the card's write stays on the card");
        assert!((3 * TILE as usize..len).all(|i| b(i) == pc(i)));
        dev.GetDeviceRemovedReason().unwrap();
        drop((reserved, window, heap, opened));
        VirtualFree(at as _, 0, MEM_RELEASE).unwrap();
    }
}

#[test]
fn a_reserved_texture_is_tiled_as_direct3d_numbers_it_and_holds_what_its_mapped_tiles_get() {
    unsafe {
        let dev = device();
        if !dev.card().sparse() {
            return println!("skipped: {} binds no sparse memory", dev.card().name());
        }
        let mut rig = Rig::new(&dev);
        const TILE: u64 = 0x1_0000;
        // 256x200 RGBA8, every level: level 0 is 2x2 tiles of 128x128 texels.
        let desc = D3D12_RESOURCE_DESC { Layout: D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE, ..texture_of(256, 200, 1, 0, RGBA8, D3D12_RESOURCE_FLAG_NONE) };
        let mut r: Option<ID3D12Resource> = None;
        dev.cast::<ID3D12Device10>().unwrap().CreateReservedResource2(&desc, D3D12_BARRIER_LAYOUT_COPY_DEST, None, None, Some(&[DXGI_FORMAT(29)]), &mut r).unwrap();
        let reserved = r.unwrap();
        assert_eq!(reserved.GetDesc().MipLevels, 9);
        let (mut tiles, mut packed, mut shape, mut n) = (0u32, D3D12_PACKED_MIP_INFO::default(), D3D12_TILE_SHAPE::default(), 9u32);
        let mut subs = [D3D12_SUBRESOURCE_TILING::default(); 9];
        dev.GetResourceTiling(&reserved, Some(&mut tiles), Some(&mut packed), Some(&mut shape), Some(&mut n), 0, subs.as_mut_ptr());
        assert_eq!((shape.WidthInTexels, shape.HeightInTexels, shape.DepthInTexels, n), (128, 128, 1, 9));
        assert_eq!((subs[0].WidthInTiles, subs[0].HeightInTiles, subs[0].StartTileIndexInOverallResource), (2, 2, 0));
        let standard = packed.NumStandardMips as usize;
        assert!(standard >= 1 && standard + packed.NumPackedMips as usize == 9, "{packed:?}");
        assert!(subs[standard..].iter().all(|s| s.StartTileIndexInOverallResource == u32::MAX && s.WidthInTiles == 0));
        assert_eq!(tiles, subs[standard - 1].StartTileIndexInOverallResource + subs[standard - 1].WidthInTiles * subs[standard - 1].HeightInTiles as u32 + packed.NumTilesForPackedMips);
        // Every tile mapped, in order, to a heap of as many tiles (one range).
        let mut heap: Option<ID3D12Heap> = None;
        dev.CreateHeap(&D3D12_HEAP_DESC { SizeInBytes: tiles as u64 * TILE, Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, Alignment: 0, Flags: D3D12_HEAP_FLAG_DENY_BUFFERS | D3D12_HEAP_FLAG_DENY_RT_DS_TEXTURES }, &mut heap).unwrap();
        let heap = heap.unwrap();
        let (at, size) = (D3D12_TILED_RESOURCE_COORDINATE::default(), D3D12_TILE_REGION_SIZE { NumTiles: tiles, ..Default::default() });
        rig.queue.UpdateTileMappings(&reserved, 1, Some(&at), Some(&size), &heap, 1, None, Some(&0), Some(&tiles), D3D12_TILE_MAPPING_FLAG_NONE);
        // Level 0 and the last level written from an upload buffer, and read back.
        let (mut fp, mut total) = (D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(), 0u64);
        dev.GetCopyableFootprints(&reserved.GetDesc(), 0, 1, 0, Some(&mut fp), None, None, Some(&mut total));
        let up = committed(&dev, D3D12_HEAP_TYPE_UPLOAD, total);
        let mut p = std::ptr::null_mut();
        up.Map(0, None, Some(&mut p)).unwrap();
        let texel = |x: usize, y: usize| [x as u8, y as u8, (x ^ y) as u8, 77];
        for y in 0..200 {
            for x in 0..256 {
                std::ptr::copy_nonoverlapping(texel(x, y).as_ptr(), (p as *mut u8).add(y * fp.Footprint.RowPitch as usize + x * 4), 4);
            }
        }
        rig.list.CopyTextureRegion(&indexed(&reserved, 0), 0, 0, 0, &placed(&up, fp), None);
        let mut last = fp;
        last.Footprint.Width = 1;
        last.Footprint.Height = 1;
        rig.list.CopyTextureRegion(&indexed(&reserved, 8), 0, 0, 0, &placed(&up, last), None);
        let (got, _) = rig.read(&reserved, 0, D3D12_RESOURCE_STATE_COPY_DEST);
        assert!((0..200).all(|y| (0..256).all(|x| got[(y * 256 + x) * 4..][..4] == texel(x, y))), "level 0 holds what was written");
        let (got, _) = rig.read(&reserved, 8, D3D12_RESOURCE_STATE_COPY_DEST);
        assert_eq!(got[..4], texel(0, 0), "the mip tail holds what was written");
        // The mapped tiles are held: the heap's memory lives while they are mapped.
        assert_eq!(reserved.texture().unwrap().sparse().unwrap().mapped(), tiles as usize);
        dev.GetDeviceRemovedReason().unwrap();
    }
}

#[test]
fn copy_resource_moves_the_bits_between_a_depth_texture_and_a_colour_one_of_its_family() {
    unsafe {
        let dev = device();
        let mut rig = Rig::new(&dev);
        // D16_UNORM (55) cleared to 0.25, copied whole into an R16_FLOAT (54) texture of its
        // size, with two levels: the colour texture holds the depth's very bits.
        let (_views, views) = heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_DSV, 1);
        let depth = texture(&dev, &texture_of(24, 16, 1, 2, 55, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL), D3D12_RESOURCE_STATE_DEPTH_WRITE);
        let colour = texture(&dev, &texture_of(24, 16, 1, 2, 54, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COPY_DEST);
        dev.CreateDepthStencilView(&depth, None, slot(views, 0));
        rig.list.ClearDepthStencilView(slot(views, 0), D3D12_CLEAR_FLAG_DEPTH, 0.25, 0, None);
        rig.list.ResourceBarrier(&[transition(&depth, D3D12_RESOURCE_STATE_DEPTH_WRITE, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        rig.list.CopyResource(&colour, &depth);
        let (bits, _) = rig.read(&depth, 0, D3D12_RESOURCE_STATE_COPY_SOURCE);
        let (got, _) = rig.read(&colour, 0, D3D12_RESOURCE_STATE_COPY_DEST);
        assert_eq!(got.len(), 24 * 16 * 2);
        assert!(bits.chunks_exact(2).all(|p| u16::from_le_bytes([p[0], p[1]]).abs_diff(16384) <= 1), "the depth reads 0.25 as 16-bit units");
        assert_eq!(got, bits, "the colour texture holds the depth's bits");
        // Back: a pattern written into the colour texture, copied whole into the depth one.
        let (mut fp, mut total) = (D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(), 0u64);
        dev.GetCopyableFootprints(&colour.GetDesc(), 0, 1, 0, Some(&mut fp), None, None, Some(&mut total));
        let up = committed(&dev, D3D12_HEAP_TYPE_UPLOAD, total);
        let mut p = std::ptr::null_mut();
        up.Map(0, None, Some(&mut p)).unwrap();
        let word = |x: usize, y: usize| (x * 1000 + y * 7) as u16;
        for y in 0..16 {
            for x in 0..24 {
                std::ptr::copy_nonoverlapping(word(x, y).to_le_bytes().as_ptr(), (p as *mut u8).add(y * fp.Footprint.RowPitch as usize + x * 2), 2);
            }
        }
        rig.list.CopyTextureRegion(&indexed(&colour, 0), 0, 0, 0, &placed(&up, fp), None);
        rig.list.ResourceBarrier(&[transition(&colour, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE), transition(&depth, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST)]);
        rig.list.CopyResource(&depth, &colour);
        let (back, _) = rig.read(&depth, 0, D3D12_RESOURCE_STATE_COPY_DEST);
        assert!((0..16).all(|y| (0..24).all(|x| u16::from_le_bytes([back[(y * 24 + x) * 2], back[(y * 24 + x) * 2 + 1]]) == word(x, y))));
        dev.GetDeviceRemovedReason().unwrap();
    }
}
