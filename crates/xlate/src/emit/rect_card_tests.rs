//! The rectangle stage (`emit::rect`) as SPIR-V, drawn on the card through the facade's
//! Direct3D 12 (the Linux host's own path: `xlate build --spirv` writes it to `rectgs/`, gfx puts
//! it in a rect-list pipeline's geometry field, the facade makes a Vulkan pipeline of it): the
//! Windows test `rect::tests::rectangles_are_drawn_whole`, the same programs, over Vulkan.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Interface, PCSTR};

use super::spirv::{external_validate, spirv_of, with_spirv, words};

/// SPIR-V words checked by spirv-val (where it is installed), as bytes.
fn checked(what: &str, w: &[u32]) -> Vec<u8> {
    match external_validate(w) {
        Some(Err(e)) => panic!("{what}: spirv-val: {e}"),
        Some(Ok(())) => {}
        None => eprintln!("{what}: spirv-val not installed: not checked"),
    }
    words::bytes(w)
}

const N: u32 = 16;

/// Three corners of the whole target, the corner between the other two first (as the tiled
/// lighting sends its tiles), second (as full-screen rectangles come) or third, as one
/// rectangle-list primitive: with the stage every texel is drawn and the interpolant (the
/// position's xy, carried as TEXCOORD0) continues linearly into the fourth corner's half; without
/// it, the half beyond the diagonal is not drawn.
#[test]
fn a_rect_list_is_drawn_whole_on_the_card_through_the_facade() {
    let ((vs_host, ps), made) = with_spirv(super::rect::tests::pass_through);
    let vs = checked("vertex program", &spirv_of(&made, &vs_host.dxil).unwrap_or_else(|e| panic!("{e}")));
    let ps_spv = checked("pixel program", &spirv_of(&made, &ps.dxil).unwrap_or_else(|e| panic!("{e}")));
    // (as `xlate build --spirv` makes it: from the vertex program alone)
    let (gs, made) = with_spirv(|| super::rect_list_gs(&vs_host.dxil, None));
    let gs = gs.unwrap();
    let gs = checked("rectangle stage", &spirv_of(&made, &gs).unwrap_or_else(|e| panic!("{e}")));
    unsafe {
        let mut dev: Option<ID3D12Device> = None;
        D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut dev).unwrap();
        let dev = dev.unwrap();
        let rd = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
            Version: D3D_ROOT_SIGNATURE_VERSION_1_1,
            Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 { Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 { Flags: D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT, ..Default::default() } },
        };
        let mut blob = None;
        D3D12SerializeVersionedRootSignature(&rd, &mut blob, None).unwrap();
        let blob = blob.unwrap();
        let rs: ID3D12RootSignature = dev.CreateRootSignature(0, std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize())).unwrap();
        let bc = |b: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: b.as_ptr() as _, BytecodeLength: b.len() };
        let names = [c"POSITION".as_ptr() as *const u8, c"TEXCOORD".as_ptr() as *const u8];
        let elements = [
            D3D12_INPUT_ELEMENT_DESC { SemanticName: PCSTR(names[0]), SemanticIndex: 0, Format: DXGI_FORMAT_R32G32B32A32_FLOAT, InputSlot: 0, AlignedByteOffset: 0, InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA, InstanceDataStepRate: 0 },
            D3D12_INPUT_ELEMENT_DESC { SemanticName: PCSTR(names[1]), SemanticIndex: 0, Format: DXGI_FORMAT_R32G32B32A32_FLOAT, InputSlot: 0, AlignedByteOffset: 16, InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA, InstanceDataStepRate: 0 },
        ];
        let pipeline = |gs: Option<&[u8]>| -> ID3D12PipelineState {
            let mut p = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::ManuallyDrop::new(Some(rs.clone())),
                VS: bc(&vs),
                GS: gs.map_or_else(D3D12_SHADER_BYTECODE::default, bc),
                PS: bc(&ps_spv),
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, DepthClipEnable: true.into(), ..Default::default() },
                InputLayout: D3D12_INPUT_LAYOUT_DESC { pInputElementDescs: elements.as_ptr(), NumElements: 2 },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            p.RTVFormats[0] = DXGI_FORMAT_R32G32B32A32_FLOAT;
            p.BlendState.RenderTarget[0].RenderTargetWriteMask = 0xf;
            let made = dev.CreateGraphicsPipelineState(&p).unwrap_or_else(|e| panic!("the pipeline (geometry stage {}): {e:?}", gs.is_some()));
            std::mem::ManuallyDrop::drop(&mut p.pRootSignature);
            made
        };
        let (whole, half) = (pipeline(Some(&gs)), pipeline(None));
        let heap = |t| D3D12_HEAP_PROPERTIES { Type: t, ..Default::default() };
        let buffer = |t, width: u64, state| {
            let d = D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: width, Height: 1, DepthOrArraySize: 1, MipLevels: 1, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ..Default::default() };
            let mut r: Option<ID3D12Resource> = None;
            dev.CreateCommittedResource(&heap(t), D3D12_HEAP_FLAG_NONE, &d, state, None, &mut r).unwrap();
            r.unwrap()
        };
        let tex_desc = D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D, Width: N as u64, Height: N, DepthOrArraySize: 1, MipLevels: 1, Format: DXGI_FORMAT_R32G32B32A32_FLOAT, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, ..Default::default() };
        let mut rt: Option<ID3D12Resource> = None;
        dev.CreateCommittedResource(&heap(D3D12_HEAP_TYPE_DEFAULT), D3D12_HEAP_FLAG_NONE, &tex_desc, D3D12_RESOURCE_STATE_RENDER_TARGET, None, &mut rt).unwrap();
        let rt = rt.unwrap();
        let pitch = N as u64 * 16;
        let rb = buffer(D3D12_HEAP_TYPE_READBACK, pitch * N as u64, D3D12_RESOURCE_STATE_COPY_DEST);
        let rtvs: ID3D12DescriptorHeap = dev.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 1, ..Default::default() }).unwrap();
        let rtv = rtvs.GetCPUDescriptorHandleForHeapStart();
        dev.CreateRenderTargetView(&rt, None, rtv);
        let q: ID3D12CommandQueue = dev.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }).unwrap();
        let f: ID3D12Fence = dev.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let mut fenced = 0;
        // Position (z 0.5, w 1) and an interpolant that is the position.
        let vertex = |(x, y): (f32, f32)| [x, y, 0.5, 1.0, x, y, 0.0, 1.0].map(f32::to_bits);
        let mut draw = |pso: &ID3D12PipelineState, corners: [(f32, f32); 3]| -> Vec<[f32; 4]> {
            let vertices: Vec<u32> = corners.map(vertex).concat();
            let vb = buffer(D3D12_HEAP_TYPE_UPLOAD, 256, D3D12_RESOURCE_STATE_GENERIC_READ);
            let mut p = std::ptr::null_mut();
            vb.Map(0, None, Some(&mut p)).unwrap();
            std::ptr::copy_nonoverlapping(vertices.as_ptr(), p as *mut u32, vertices.len());
            let a: ID3D12CommandAllocator = dev.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let l: ID3D12GraphicsCommandList = dev.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &a, pso).unwrap();
            let v = l.vtable();
            l.ClearRenderTargetView(rtv, &[-1.0, -1.0, -1.0, -1.0], None);
            l.OMSetRenderTargets(1, Some(&rtv), false, None);
            l.SetGraphicsRootSignature(&rs);
            l.RSSetViewports(&[D3D12_VIEWPORT { Width: N as f32, Height: N as f32, MaxDepth: 1.0, ..Default::default() }]);
            l.RSSetScissorRects(&[RECT { right: N as i32, bottom: N as i32, ..Default::default() }]);
            l.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            (v.IASetVertexBuffers)(l.as_raw(), 0, 1, &D3D12_VERTEX_BUFFER_VIEW { BufferLocation: vb.GetGPUVirtualAddress(), SizeInBytes: 96, StrideInBytes: 32 });
            l.DrawInstanced(3, 1, 0, 0);
            let barrier = D3D12_RESOURCE_BARRIER {
                Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
                Anonymous: D3D12_RESOURCE_BARRIER_0 { Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER { pResource: std::mem::ManuallyDrop::new(Some(rt.clone())), Subresource: 0, StateBefore: D3D12_RESOURCE_STATE_RENDER_TARGET, StateAfter: D3D12_RESOURCE_STATE_COPY_SOURCE }) },
                ..Default::default()
            };
            l.ResourceBarrier(std::slice::from_ref(&barrier));
            let src = D3D12_TEXTURE_COPY_LOCATION { pResource: std::mem::ManuallyDrop::new(Some(rt.clone())), Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 } };
            let fp = D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 0, Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT_R32G32B32A32_FLOAT, Width: N, Height: N, Depth: 1, RowPitch: pitch as u32 } };
            let dst = D3D12_TEXTURE_COPY_LOCATION { pResource: std::mem::ManuallyDrop::new(Some(rb.clone())), Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT, Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: fp } };
            l.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            let back = D3D12_RESOURCE_BARRIER {
                Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
                Anonymous: D3D12_RESOURCE_BARRIER_0 { Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER { pResource: std::mem::ManuallyDrop::new(Some(rt.clone())), Subresource: 0, StateBefore: D3D12_RESOURCE_STATE_COPY_SOURCE, StateAfter: D3D12_RESOURCE_STATE_RENDER_TARGET }) },
                ..Default::default()
            };
            l.ResourceBarrier(std::slice::from_ref(&back));
            l.Close().unwrap();
            q.ExecuteCommandLists(&[Some(l.cast().unwrap())]);
            fenced += 1;
            q.Signal(&f, fenced).unwrap();
            let t = std::time::Instant::now();
            while f.GetCompletedValue() < fenced {
                assert!(t.elapsed().as_secs() < 30, "the card finished the list");
                std::thread::yield_now();
            }
            dev.GetDeviceRemovedReason().unwrap();
            let mut ptr = std::ptr::null_mut();
            rb.Map(0, None, Some(&mut ptr)).unwrap();
            let px = std::slice::from_raw_parts(ptr as *const [f32; 4], (N * N) as usize).to_vec();
            rb.Unmap(0, None);
            px
        };
        for (name, corners) in [("corner first", [(-1.0, 1.0), (-1.0, -1.0), (1.0, 1.0)]), ("corner second", [(-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]), ("corner third", [(-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)])] {
            let got = draw(&whole, corners);
            for (i, texel) in got.iter().enumerate() {
                let (x, y) = ((i as u32 % N) as f32, (i as u32 / N) as f32);
                let h = N as f32 / 2.0;
                let want = [(x + 0.5) / h - 1.0, 1.0 - (y + 0.5) / h, 0.0, 1.0];
                assert!(texel.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-4), "{name}: texel {i} is {texel:?}, not {want:?}");
            }
            let without = draw(&half, corners);
            let missing = without.iter().zip(&got).filter(|(a, b)| a != b).count();
            assert!(missing as u32 >= N * N / 2 - N, "{name}: only {missing} texels need the stage");
        }
    }
}
