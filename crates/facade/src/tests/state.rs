//! Root signatures, command signatures, queries and a list's state, through the bindings' own
//! names: what a root signature is written as (bytes compared with a case worked out by hand,
//! and a full one read back field for field), what the card's queries give (timestamps that
//! grow across work, an occlusion count of nothing drawn), what a list keeps, and how a
//! pipeline is refused.

use super::graphics::Rig;
use super::*;
use crate::Win32::Graphics::Direct3D::ID3DBlob;

/// A blob's bytes, as a caller reads them.
unsafe fn bytes_of(b: &ID3DBlob) -> Vec<u8> {
    unsafe { std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()) }.to_vec()
}

fn words(b: &[u8]) -> Vec<u32> {
    b.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect()
}

#[test]
fn the_containers_digest_is_md5s_compression_with_direct3ds_last_block() {
    // MD5's own compression, checked on the RFC's "abc" with MD5's own padding.
    let mut block = b"abc".to_vec();
    block.push(0x80);
    block.resize(56, 0);
    block.extend(24u64.to_le_bytes());
    let mut state = [0x6745_2301u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    crate::roots::md5_block(&mut state, &block);
    let hex: String = state.iter().flat_map(|s| s.to_le_bytes()).map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, "900150983cd24fb0d6963f7d28e17f72");
    // The last block as Direct3D lays it, for a short input: the bit count first, the bytes,
    // 0x80, zeros, and 2 x length + 1 last; one compression of exactly that block.
    let data = b"root";
    let mut last = Vec::new();
    last.extend(32u32.to_le_bytes());
    last.extend(data);
    last.push(0x80);
    last.resize(60, 0);
    last.extend(9u32.to_le_bytes());
    let mut state = [0x6745_2301u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    crate::roots::md5_block(&mut state, &last);
    let want: Vec<u8> = state.iter().flat_map(|s| s.to_le_bytes()).collect();
    assert_eq!(crate::roots::digest(data).to_vec(), want);
    // Past 55 bytes left, two blocks: the bytes, 0x80 and zeros; then the count, zeros, the last word.
    let long = [7u8; 60];
    let (mut a, mut b) = (long.to_vec(), vec![0u8; 64]);
    a.push(0x80);
    a.resize(64, 0);
    b[..4].copy_from_slice(&480u32.to_le_bytes());
    b[60..].copy_from_slice(&121u32.to_le_bytes());
    let mut state = [0x6745_2301u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    crate::roots::md5_block(&mut state, &a);
    crate::roots::md5_block(&mut state, &b);
    assert_eq!(crate::roots::digest(&long).to_vec(), state.iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<u8>>());
}

#[test]
fn a_small_root_signature_is_written_byte_for_byte_as_worked_out_by_hand() {
    unsafe {
        // One parameter of four 32-bit constants at b2 (space 0), seen by all; the input layout flag.
        let p = D3D12_ROOT_PARAMETER { ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS, Anonymous: D3D12_ROOT_PARAMETER_0 { Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 2, RegisterSpace: 0, Num32BitValues: 4 } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL };
        let d = D3D12_ROOT_SIGNATURE_DESC { NumParameters: 1, pParameters: &p, NumStaticSamplers: 0, pStaticSamplers: std::ptr::null(), Flags: D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT };
        let mut blob = None;
        D3D12SerializeRootSignature(&d, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None).unwrap();
        let b = bytes_of(blob.as_ref().unwrap());
        // The container: 32 bytes of head, one part's offset (36), the part's name and size (48).
        // RTS0: version 1, 1 parameter at 24, 0 samplers at 48, flags 1; the parameter (type 1,
        // visibility 0, at 36); its constants (register 2, space 0, 4 values).
        let mut want = b"DXBC".to_vec();
        want.extend([0u8; 16]);
        for w in [1u32, 92, 1, 36] {
            want.extend(w.to_le_bytes());
        }
        want.extend(b"RTS0");
        for w in [48u32, 1, 1, 24, 0, 48, 1, 1, 0, 36, 2, 0, 4] {
            want.extend(w.to_le_bytes());
        }
        assert_eq!(b.len(), 92);
        assert_eq!(&b[..4], &want[..4]);
        assert_eq!(&b[20..], &want[20..], "everything but the digest");
        assert_eq!(&b[4..20], &crate::roots::digest(&b[20..]), "the digest of the rest");
        // Read back by the 1.0 reader, through its table as code built for Windows calls it.
        let mut raw = std::ptr::null_mut();
        D3D12CreateRootSignatureDeserializer(b.as_ptr() as _, b.len(), &ID3D12RootSignatureDeserializer::IID, &mut raw).unwrap();
        let v = &**(raw as *const *const ID3D12RootSignatureDeserializer_Vtbl);
        let back = &*(v.GetRootSignatureDesc)(raw);
        assert_eq!((back.NumParameters, back.NumStaticSamplers, back.Flags), (1, 0, D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT));
        let bp = &*back.pParameters;
        assert_eq!((bp.ParameterType, bp.ShaderVisibility, bp.Anonymous.Constants), (p.ParameterType, p.ShaderVisibility, p.Anonymous.Constants));
        assert_eq!(((v.base__.AddRef)(raw), (v.base__.Release)(raw), (v.base__.Release)(raw)), (2, 1, 0), "the reader's count, through its table");
        // The blob through its own table, as the game reads one: Windows' calling convention.
        let blob = blob.unwrap();
        let t = &**(blob.as_raw() as *const *const crate::Win32::Graphics::Direct3D::ID3DBlob_Vtbl);
        assert_eq!(((t.GetBufferSize)(blob.as_raw()), (t.GetBufferPointer)(blob.as_raw()) as usize), (92, blob.GetBufferPointer() as usize));
        // Only a 1.0 description serializes as 1.0.
        assert_eq!(D3D12SerializeRootSignature(&d, D3D_ROOT_SIGNATURE_VERSION_1_1, &mut None, None).unwrap_err().code(), E_INVALIDARG);
    }
}

#[test]
fn a_full_root_signature_is_read_back_field_for_field_at_each_version() {
    unsafe {
        let dev = device();
        let ranges = [
            D3D12_DESCRIPTOR_RANGE1 { RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV, NumDescriptors: 8, BaseShaderRegister: 1, RegisterSpace: 3, Flags: D3D12_DESCRIPTOR_RANGE_FLAGS(0x8), OffsetInDescriptorsFromTableStart: 0 },
            D3D12_DESCRIPTOR_RANGE1 { RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV, NumDescriptors: u32::MAX, BaseShaderRegister: 0, RegisterSpace: 0, Flags: D3D12_DESCRIPTOR_RANGE_FLAG_DESCRIPTORS_VOLATILE, OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND },
        ];
        let samplers_range = [D3D12_DESCRIPTOR_RANGE1 { RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SAMPLER, NumDescriptors: 4, BaseShaderRegister: 0, RegisterSpace: 0, Flags: D3D12_DESCRIPTOR_RANGE_FLAGS(0), OffsetInDescriptorsFromTableStart: 0 }];
        let params = [
            D3D12_ROOT_PARAMETER1 { ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE, Anonymous: D3D12_ROOT_PARAMETER1_0 { DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 { NumDescriptorRanges: 2, pDescriptorRanges: ranges.as_ptr() } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL },
            D3D12_ROOT_PARAMETER1 { ParameterType: D3D12_ROOT_PARAMETER_TYPE_CBV, Anonymous: D3D12_ROOT_PARAMETER1_0 { Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: 5, RegisterSpace: 1, Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_STATIC_WHILE_SET_AT_EXECUTE } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL },
            D3D12_ROOT_PARAMETER1 { ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS, Anonymous: D3D12_ROOT_PARAMETER1_0 { Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 901, Num32BitValues: 3 } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_VERTEX },
            D3D12_ROOT_PARAMETER1 { ParameterType: D3D12_ROOT_PARAMETER_TYPE_SRV, Anonymous: D3D12_ROOT_PARAMETER1_0 { Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: 2, RegisterSpace: 7, Flags: D3D12_ROOT_DESCRIPTOR_FLAG_NONE } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL },
            D3D12_ROOT_PARAMETER1 { ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV, Anonymous: D3D12_ROOT_PARAMETER1_0 { Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: 9, RegisterSpace: 0, Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL },
            D3D12_ROOT_PARAMETER1 { ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE, Anonymous: D3D12_ROOT_PARAMETER1_0 { DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 { NumDescriptorRanges: 1, pDescriptorRanges: samplers_range.as_ptr() } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL },
        ];
        let samplers = [D3D12_STATIC_SAMPLER_DESC { Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D12_TEXTURE_ADDRESS_MODE_WRAP, AddressV: D3D12_TEXTURE_ADDRESS_MODE_WRAP, AddressW: D3D12_TEXTURE_ADDRESS_MODE_WRAP, MipLODBias: -0.5, MaxAnisotropy: 16, ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER, BorderColor: D3D12_STATIC_BORDER_COLOR(1), MinLOD: 0.0, MaxLOD: 1000.0, ShaderRegister: 3, RegisterSpace: 2, ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL }];
        let flags = D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT | D3D12_ROOT_SIGNATURE_FLAG_CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED;
        let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC { Version: D3D_ROOT_SIGNATURE_VERSION_1_1, Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 { Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 { NumParameters: params.len() as u32, pParameters: params.as_ptr(), NumStaticSamplers: 1, pStaticSamplers: samplers.as_ptr(), Flags: flags } } };
        let mut blob = None;
        D3D12SerializeVersionedRootSignature(&desc, &mut blob, None).unwrap();
        let b = bytes_of(blob.as_ref().unwrap());
        // Read back at 1.1: every field as given.
        let mut raw = std::ptr::null_mut();
        D3D12CreateVersionedRootSignatureDeserializer(b.as_ptr() as _, b.len(), &ID3D12VersionedRootSignatureDeserializer::IID, &mut raw).unwrap();
        let reader = ID3D12VersionedRootSignatureDeserializer::from_raw(raw);
        let back = &*reader.GetRootSignatureDescAtVersion(D3D_ROOT_SIGNATURE_VERSION_1_1).unwrap();
        assert_eq!((back.Version, (*reader.GetUnconvertedRootSignatureDesc()).Version), (D3D_ROOT_SIGNATURE_VERSION_1_1, D3D_ROOT_SIGNATURE_VERSION_1_1));
        let r = back.Anonymous.Desc_1_1;
        assert_eq!((r.NumParameters, r.NumStaticSamplers, r.Flags), (6, 1, flags));
        for (i, (got, want)) in std::slice::from_raw_parts(r.pParameters, 6).iter().zip(&params).enumerate() {
            assert_eq!((got.ParameterType, got.ShaderVisibility), (want.ParameterType, want.ShaderVisibility), "parameter {i}");
            match want.ParameterType {
                D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE => {
                    let (g, w) = (got.Anonymous.DescriptorTable, want.Anonymous.DescriptorTable);
                    assert_eq!(std::slice::from_raw_parts(g.pDescriptorRanges, g.NumDescriptorRanges as usize), std::slice::from_raw_parts(w.pDescriptorRanges, w.NumDescriptorRanges as usize), "parameter {i}");
                }
                D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS => assert_eq!(got.Anonymous.Constants, want.Anonymous.Constants),
                _ => assert_eq!(got.Anonymous.Descriptor, want.Anonymous.Descriptor, "parameter {i}"),
            }
        }
        assert_eq!(*r.pStaticSamplers, samplers[0]);
        // At 1.2 the same, the sampler with no flags; at 1.0 refused: its flags have no 1.0 form.
        let r2 = (*reader.GetRootSignatureDescAtVersion(D3D_ROOT_SIGNATURE_VERSION_1_2).unwrap()).Anonymous.Desc_1_2;
        assert_eq!(((*r2.pStaticSamplers).MaxAnisotropy, (*r2.pStaticSamplers).Flags.0, r2.NumParameters), (16, 0, 6));
        let e = reader.GetRootSignatureDescAtVersion(D3D_ROOT_SIGNATURE_VERSION_1_0).unwrap_err();
        assert!(e.code() == E_INVALIDARG && e.message().contains("no 1.0 form"), "{e}");
        // A root signature made from the bytes keeps what they say.
        let root: ID3D12RootSignature = dev.CreateRootSignature(0, &b).unwrap();
        assert_eq!((root.bytes(), root.signature().parameters.len(), root.signature().version), (&b[..], 6, 2));
        let mut from: Option<ID3D12Device> = None;
        root.GetDevice(&mut from).unwrap();
        assert!(from.as_ref() == Some(&dev));
        // Bytes that are not a root signature are refused: a digest that does not match, no
        // container, a container with no RTS0 part.
        let mut bad = b.clone();
        bad[60] ^= 1;
        let e = dev.CreateRootSignature::<ID3D12RootSignature>(0, &bad).unwrap_err();
        assert!(e.code() == E_INVALIDARG && e.message().contains("digest"), "{e}");
        assert_eq!(dev.CreateRootSignature::<ID3D12RootSignature>(0, &[0u8; 8]).unwrap_err().code(), E_INVALIDARG);
        let other = crate::roots::container(&[(*b"SHEX", &[1, 2, 3, 4])]);
        assert!(dev.CreateRootSignature::<ID3D12RootSignature>(0, &other).unwrap_err().message().contains("no RTS0"));
        // A 1.0 signature read at 1.1 has the flags 1.0 means: all volatile.
        let p0 = [D3D12_ROOT_PARAMETER { ParameterType: D3D12_ROOT_PARAMETER_TYPE_CBV, Anonymous: D3D12_ROOT_PARAMETER_0 { Descriptor: D3D12_ROOT_DESCRIPTOR { ShaderRegister: 0, RegisterSpace: 0 } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL }];
        let mut b0 = None;
        D3D12SerializeRootSignature(&D3D12_ROOT_SIGNATURE_DESC { NumParameters: 1, pParameters: p0.as_ptr(), ..Default::default() }, D3D_ROOT_SIGNATURE_VERSION_1, &mut b0, None).unwrap();
        let b0 = bytes_of(&b0.unwrap());
        D3D12CreateVersionedRootSignatureDeserializer(b0.as_ptr() as _, b0.len(), &ID3D12VersionedRootSignatureDeserializer::IID, &mut raw).unwrap();
        let r0 = ID3D12VersionedRootSignatureDeserializer::from_raw(raw);
        let one = (*r0.GetRootSignatureDescAtVersion(D3D_ROOT_SIGNATURE_VERSION_1_1).unwrap()).Anonymous.Desc_1_1;
        assert_eq!((*one.pParameters).Anonymous.Descriptor.Flags, D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE);
        assert_eq!((*r0.GetUnconvertedRootSignatureDesc()).Version, D3D_ROOT_SIGNATURE_VERSION_1_0);
    }
}

#[test]
fn a_description_direct3d_refuses_is_refused_with_its_reason_in_the_error_blob() {
    unsafe {
        let mixed = [
            D3D12_DESCRIPTOR_RANGE1 { RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SAMPLER, NumDescriptors: 1, ..Default::default() },
            D3D12_DESCRIPTOR_RANGE1 { RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV, NumDescriptors: 1, ..Default::default() },
        ];
        let table = D3D12_ROOT_PARAMETER1 { ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE, Anonymous: D3D12_ROOT_PARAMETER1_0 { DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 { NumDescriptorRanges: 2, pDescriptorRanges: mixed.as_ptr() } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL };
        let one = |p: &D3D12_ROOT_PARAMETER1| D3D12_VERSIONED_ROOT_SIGNATURE_DESC { Version: D3D_ROOT_SIGNATURE_VERSION_1_1, Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 { Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 { NumParameters: 1, pParameters: p, ..Default::default() } } };
        let (mut blob, mut errors) = (None, None);
        let e = D3D12SerializeVersionedRootSignature(&one(&table), &mut blob, Some(&mut errors)).unwrap_err();
        assert_eq!(e.code(), E_INVALIDARG);
        assert!(blob.is_none());
        let text = String::from_utf8(bytes_of(errors.as_ref().unwrap())).unwrap();
        assert!(text.contains("mixes sampler ranges") && text.ends_with('\0'), "{text}");
        // Over the 64 words a root signature has.
        let big = D3D12_ROOT_PARAMETER1 { ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS, Anonymous: D3D12_ROOT_PARAMETER1_0 { Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 65 } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL };
        assert!(D3D12SerializeVersionedRootSignature(&one(&big), &mut blob, None).unwrap_err().message().contains("of the 64"));
        // A version Direct3D has not; a type it has not.
        let mut v = one(&big);
        v.Version = D3D_ROOT_SIGNATURE_VERSION(9);
        assert_eq!(D3D12SerializeVersionedRootSignature(&v, &mut blob, None).unwrap_err().code(), E_INVALIDARG);
        let odd = D3D12_ROOT_PARAMETER1 { ParameterType: D3D12_ROOT_PARAMETER_TYPE(7), ..big };
        assert!(D3D12SerializeVersionedRootSignature(&one(&odd), &mut blob, None).unwrap_err().message().contains("type 7"));
    }
}

#[test]
fn a_command_signature_is_checked_as_direct3d_checks_it_and_kept() {
    unsafe {
        let dev = device();
        let draw = D3D12_INDIRECT_ARGUMENT_DESC { Type: D3D12_INDIRECT_ARGUMENT_TYPE_DRAW, ..Default::default() };
        let mut made: Option<ID3D12CommandSignature> = None;
        dev.CreateCommandSignature(&D3D12_COMMAND_SIGNATURE_DESC { ByteStride: 16, NumArgumentDescs: 1, pArgumentDescs: &draw, NodeMask: 0 }, None, &mut made).unwrap();
        let s = made.take().unwrap();
        assert_eq!((s.signature().stride, s.signature().arguments.len(), s.signature().root.is_none()), (16, 1, true));
        assert!(s.cast::<ID3D12Pageable>().is_ok());
        // Through the table, as gfx makes the game's five: a dispatch of 12 bytes.
        let dispatch = D3D12_INDIRECT_ARGUMENT_DESC { Type: D3D12_INDIRECT_ARGUMENT_TYPE_DISPATCH, ..Default::default() };
        let mut raw = std::ptr::null_mut();
        assert_eq!((dev.vtable().CreateCommandSignature)(dev.as_raw(), &D3D12_COMMAND_SIGNATURE_DESC { ByteStride: 12, NumArgumentDescs: 1, pArgumentDescs: &dispatch, NodeMask: 0 }, std::ptr::null_mut(), &ID3D12CommandSignature::IID, &mut raw), S_OK);
        drop(ID3D12CommandSignature::from_raw(raw));
        // Refused: a stride shorter than the arguments or off 4 bytes, a draw before another
        // argument, a root constant with no root signature, a type Direct3D has not.
        let short = D3D12_COMMAND_SIGNATURE_DESC { ByteStride: 12, NumArgumentDescs: 1, pArgumentDescs: &draw, NodeMask: 0 };
        assert_eq!(dev.CreateCommandSignature::<_, ID3D12CommandSignature>(&short, None, &mut None).unwrap_err().code(), E_INVALIDARG);
        assert_eq!(dev.CreateCommandSignature::<_, ID3D12CommandSignature>(&D3D12_COMMAND_SIGNATURE_DESC { ByteStride: 18, ..short }, None, &mut None).unwrap_err().code(), E_INVALIDARG);
        let mut constant = D3D12_INDIRECT_ARGUMENT_DESC { Type: D3D12_INDIRECT_ARGUMENT_TYPE(5), ..Default::default() };
        constant.Anonymous.Constant = D3D12_INDIRECT_ARGUMENT_DESC_0_1 { RootParameterIndex: 0, DestOffsetIn32BitValues: 0, Num32BitValuesToSet: 2 };
        let two = [draw, constant];
        let e = dev.CreateCommandSignature::<_, ID3D12CommandSignature>(&D3D12_COMMAND_SIGNATURE_DESC { ByteStride: 24, NumArgumentDescs: 2, pArgumentDescs: two.as_ptr(), NodeMask: 0 }, None, &mut None).unwrap_err();
        assert!(e.message().contains("not the last"), "{e}");
        let two = [constant, draw];
        let e = dev.CreateCommandSignature::<_, ID3D12CommandSignature>(&D3D12_COMMAND_SIGNATURE_DESC { ByteStride: 24, NumArgumentDescs: 2, pArgumentDescs: two.as_ptr(), NodeMask: 0 }, None, &mut None).unwrap_err();
        assert!(e.message().contains("no root signature"), "{e}");
        let odd = D3D12_INDIRECT_ARGUMENT_DESC { Type: D3D12_INDIRECT_ARGUMENT_TYPE(0x69), ..Default::default() };
        assert_eq!(dev.CreateCommandSignature::<_, ID3D12CommandSignature>(&D3D12_COMMAND_SIGNATURE_DESC { ByteStride: 12, NumArgumentDescs: 1, pArgumentDescs: &odd, NodeMask: 0 }, None, &mut None).unwrap_err().code(), E_INVALIDARG);
        // With a root signature of one constants parameter: a root constant takes its place.
        let p = D3D12_ROOT_PARAMETER { ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS, Anonymous: D3D12_ROOT_PARAMETER_0 { Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 2 } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL };
        let mut blob = None;
        D3D12SerializeRootSignature(&D3D12_ROOT_SIGNATURE_DESC { NumParameters: 1, pParameters: &p, ..Default::default() }, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None).unwrap();
        let root: ID3D12RootSignature = dev.CreateRootSignature(0, &bytes_of(&blob.unwrap())).unwrap();
        dev.CreateCommandSignature(&D3D12_COMMAND_SIGNATURE_DESC { ByteStride: 24, NumArgumentDescs: 2, pArgumentDescs: two.as_ptr(), NodeMask: 0 }, &root, &mut made).unwrap();
        assert!(made.unwrap().signature().root.as_ref() == Some(&root));
    }
}

/// The queries a recording uses are reset by its prologue, each time the list is executed; a
/// query used twice in one recording is reset again before its second use.
#[test]
fn a_lists_queries_are_reset_before_it_each_run_and_one_used_twice_is_reset_between() {
    unsafe {
        let dev = device();
        let card = dev.card().clone();
        if card.facts().timestamp_bits == 0 {
            return println!("skipped: {}'s queue keeps no timestamps", card.name());
        }
        let mut rig = Rig::new(&dev);
        let mut stamps: Option<ID3D12QueryHeap> = None;
        dev.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 8, NodeMask: 0 }, &mut stamps).unwrap();
        let stamps = stamps.unwrap();
        let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 64);
        let (a, b) = (committed(&dev, D3D12_HEAP_TYPE_DEFAULT, 16 << 20), committed(&dev, D3D12_HEAP_TYPE_DEFAULT, 16 << 20));
        // Query 2 written, resolved, written again after work and resolved again; query 3 once.
        rig.list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 2);
        rig.list.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 2, 1, &back, 0);
        rig.list.CopyBufferRegion(&b, 0, &a, 0, 16 << 20);
        rig.list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 2);
        rig.list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 3);
        rig.list.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 2, 2, &back, 8);
        rig.list.Close().unwrap();
        let mut p = std::ptr::null_mut();
        back.Map(0, None, Some(&mut p)).unwrap();
        let got = |n: usize| std::slice::from_raw_parts(p as *const u64, n).to_vec();
        // The same closed list run twice: each run's values are its own (the prologue reset the
        // queries again), later than the run before's.
        let mut last = 0u64;
        for run in 0..2 {
            std::ptr::write_bytes(p as *mut u8, 0xee, 64);
            rig.queue.ExecuteCommandLists(&[Some(rig.list.cast().unwrap())]);
            rig.signalled += 1;
            rig.queue.Signal(&rig.fence, rig.signalled).unwrap();
            rig.fence.SetEventOnCompletion(rig.signalled, rig.event).unwrap();
            assert_eq!(WaitForSingleObject(rig.event, 30_000), WAIT_OBJECT_0);
            dev.GetDeviceRemovedReason().unwrap();
            let v = got(3);
            assert!(v.iter().all(|&t| t != 0xeeee_eeee_eeee_eeee), "run {run}: every query resolved: {v:#x?}");
            assert!(v[0] > last && v[1] >= v[0] && v[2] >= v[1], "run {run}: the second write of query 2 is its own, after the first: {v:#x?} (last run {last:#x})");
            last = v[2];
        }
    }
}

#[test]
fn timestamps_grow_across_the_cards_work_and_an_occlusion_query_counts_nothing_drawn() {
    unsafe {
        let dev = device();
        let card = dev.card().clone();
        let mut rig = Rig::new(&dev);
        if card.facts().timestamp_bits == 0 {
            assert_eq!(rig.queue.GetTimestampFrequency().unwrap_err().code(), HRESULT(0x887A_0004u32 as i32));
            println!("skipped: {}'s queue keeps no timestamps", card.name());
            return;
        }
        // The frequency, by method and through the table: ticks a second from the tick's length.
        let f = rig.queue.GetTimestampFrequency().unwrap();
        let mut by_table = 0u64;
        assert_eq!(((rig.queue.vtable().GetTimestampFrequency)(rig.queue.as_raw(), &mut by_table), by_table), (S_OK, f));
        assert_eq!(f, (1e9 / card.facts().timestamp_period as f64).round() as u64);
        let mut stamps: Option<ID3D12QueryHeap> = None;
        dev.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 4, NodeMask: 0 }, &mut stamps).unwrap();
        let mut occlusion: Option<ID3D12QueryHeap> = None;
        dev.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_OCCLUSION, Count: 2, NodeMask: 0 }, &mut occlusion).unwrap();
        let (stamps, occlusion) = (stamps.unwrap(), occlusion.unwrap());
        let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 64);
        // Two timestamps around some work (copies of 64 MiB), an occlusion query of nothing.
        let (a, b) = (committed(&dev, D3D12_HEAP_TYPE_DEFAULT, 64 << 20), committed(&dev, D3D12_HEAP_TYPE_DEFAULT, 64 << 20));
        rig.list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0);
        for _ in 0..4 {
            rig.list.CopyBufferRegion(&b, 0, &a, 0, 64 << 20);
            rig.list.CopyBufferRegion(&a, 0, &b, 0, 64 << 20);
        }
        rig.list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
        let v = rig.list.vtable();
        (v.BeginQuery)(rig.list.as_raw(), occlusion.as_raw(), D3D12_QUERY_TYPE_OCCLUSION, 1);
        (v.EndQuery)(rig.list.as_raw(), occlusion.as_raw(), D3D12_QUERY_TYPE_OCCLUSION, 1);
        rig.list.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &back, 0);
        (v.ResolveQueryData)(rig.list.as_raw(), occlusion.as_raw(), D3D12_QUERY_TYPE_OCCLUSION, 1, 1, back.as_raw(), 16);
        let mut p = std::ptr::null_mut();
        back.Map(0, None, Some(&mut p)).unwrap();
        std::ptr::write_bytes(p as *mut u8, 0xee, 64);
        rig.run();
        let got = std::slice::from_raw_parts(p as *const u64, 3);
        let ticks = got[1].wrapping_sub(got[0]);
        assert!(got[1] > got[0] && got[0] != 0xeeee_eeee_eeee_eeee, "timestamps {:#x} then {:#x}", got[0], got[1]);
        println!("512 MiB of copies on {}: {ticks} ticks, {:.3} ms", card.name(), ticks as f64 * 1e3 / f as f64);
        assert_eq!(got[2], 0, "an occlusion query with nothing drawn counts no sample");
        // A query the heap has not, or of a type it does not hold, is left out (and said).
        rig.list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 4);
        rig.list.EndQuery(&occlusion, D3D12_QUERY_TYPE_TIMESTAMP, 0);
        rig.list.Close().unwrap();
        // Heaps Direct3D has and this port has not written: E_NOTIMPL by name; none of no size.
        let e = dev.CreateQueryHeap::<ID3D12QueryHeap>(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE(2), Count: 1, NodeMask: 0 }, &mut None).unwrap_err();
        assert_eq!((e.code(), e.message()), (E_NOTIMPL, "ID3D12Device::CreateQueryHeap of pipeline statistics is not yet written over Vulkan".to_string()));
        assert_eq!(dev.CreateQueryHeap::<ID3D12QueryHeap>(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 0, NodeMask: 0 }, &mut None).unwrap_err().code(), E_INVALIDARG);
        // The two clocks read together, where the card can: the processor's in
        // QueryPerformanceCounter's units, now; else refused with the reason.
        let (mut gpu, mut cpu) = (0u64, 0u64);
        let mut qpc = 0i64;
        match rig.queue.GetClockCalibration(&mut gpu, &mut cpu) {
            Ok(()) => {
                win::process::QueryPerformanceCounter(&mut qpc);
                assert!(gpu != 0 && (qpc as u64).abs_diff(cpu) < 10_000_000, "cpu {cpu}, now {qpc}");
                let mut g2 = 0u64;
                assert_eq!((rig.queue.vtable().GetClockCalibration)(rig.queue.as_raw(), &mut g2, &mut cpu), S_OK);
                assert!(g2 >= gpu);
            }
            Err(e) => {
                assert!(!card.facts().calibrated_timestamps && e.code() == HRESULT(0x887A_0004u32 as i32), "{e}");
                println!("skipped the calibration: {e}");
            }
        }
    }
}

#[test]
fn a_list_keeps_what_its_state_calls_set_and_starts_anew_at_its_reset() {
    unsafe {
        let dev = device();
        let mut rig = Rig::new(&dev);
        let l = &rig.list;
        let v = l.vtable();
        let raw = l.as_raw();
        let p = D3D12_ROOT_PARAMETER { ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS, Anonymous: D3D12_ROOT_PARAMETER_0 { Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 4 } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL };
        let mut blob = None;
        D3D12SerializeRootSignature(&D3D12_ROOT_SIGNATURE_DESC { NumParameters: 1, pParameters: &p, ..Default::default() }, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None).unwrap();
        let root: ID3D12RootSignature = dev.CreateRootSignature(0, &bytes_of(&blob.unwrap())).unwrap();
        let views: ID3D12DescriptorHeap = dev.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: 16, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 }).unwrap();
        // By method and through the table alike, as gfx calls both.
        l.SetDescriptorHeaps(&[Some(views.clone())]);
        l.SetGraphicsRootSignature(&root);
        (v.SetComputeRootSignature)(raw, root.as_raw());
        (v.SetGraphicsRoot32BitConstants)(raw, 0, 2, [7u32, 8].as_ptr() as _, 1);
        (v.SetGraphicsRoot32BitConstant)(raw, 0, 9, 3);
        l.SetComputeRoot32BitConstant(0, 5, 0);
        (v.SetGraphicsRootDescriptorTable)(raw, 2, views.GetGPUDescriptorHandleForHeapStart());
        (v.SetGraphicsRootConstantBufferView)(raw, 3, 0x1000);
        l.SetComputeRootUnorderedAccessView(1, 0x2000);
        let viewport = D3D12_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: 64.0, Height: 32.0, MinDepth: 0.0, MaxDepth: 1.0 };
        (v.RSSetViewports)(raw, 1, &viewport);
        l.RSSetScissorRects(&[RECT { left: 1, top: 2, right: 3, bottom: 4 }]);
        l.IASetPrimitiveTopology(crate::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        let ib = D3D12_INDEX_BUFFER_VIEW { BufferLocation: 0x3000, SizeInBytes: 96, Format: crate::Win32::Graphics::Dxgi::Common::DXGI_FORMAT(57) };
        l.IASetIndexBuffer(Some(&ib));
        let vbs = [D3D12_VERTEX_BUFFER_VIEW { BufferLocation: 0x4000, SizeInBytes: 64, StrideInBytes: 16 }, D3D12_VERTEX_BUFFER_VIEW { BufferLocation: 0x5000, SizeInBytes: 32, StrideInBytes: 8 }];
        (v.IASetVertexBuffers)(raw, 3, 2, vbs.as_ptr());
        (v.OMSetBlendFactor)(raw, [0.5f32, 0.25, 0.0, 1.0].as_ptr());
        (v.OMSetStencilRef)(raw, 0x7f);
        rig.list.cast::<ID3D12GraphicsCommandList1>().unwrap().OMSetDepthBounds(0.25, 0.75);
        rig.list.cast::<ID3D12GraphicsCommandList5>().unwrap().RSSetShadingRate(D3D12_SHADING_RATE(0x5), None);
        // A render target's record is read at the call: changed afterwards, the list keeps the old.
        let target = super::graphics::texture(&dev, &super::graphics::texture_of(8, 8, 1, 1, 28, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET), D3D12_RESOURCE_STATE_RENDER_TARGET);
        let (_rtvs, rtv) = super::graphics::heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 2);
        dev.CreateRenderTargetView(&target, None, rtv);
        (v.OMSetRenderTargets)(raw, 2, &rtv, true.into(), std::ptr::null());
        dev.CreateRenderTargetView(None::<&ID3D12Resource>, None, rtv);
        let marker = *b"frame 1\0";
        (v.BeginEvent)(raw, 1, marker.as_ptr() as _, 8);
        (v.SetMarker)(raw, 1, b"mark\0".as_ptr() as _, 5);
        let s = rig.list.list().unwrap().bound();
        assert!(s.heaps.len() == 1 && s.heaps[0] == views);
        assert!(s.graphics.root.as_ref() == Some(&root) && s.compute.root.as_ref() == Some(&root));
        use crate::work::Arg;
        assert_eq!(s.graphics.args, vec![Some(Arg::Constants(vec![0, 7, 8, 9])), None, Some(Arg::Table(views.GetGPUDescriptorHandleForHeapStart().ptr)), Some(Arg::View(0x1000))]);
        assert_eq!(s.compute.args, vec![Some(Arg::Constants(vec![5])), Some(Arg::View(0x2000))]);
        assert_eq!((s.viewports, s.scissors), (vec![viewport], vec![RECT { left: 1, top: 2, right: 3, bottom: 4 }]));
        assert_eq!((s.topology.map(|t| t.0), s.index_buffer), (Some(4), Some(ib)));
        assert_eq!((&s.vertex_buffers[2..6], s.blend_factor, s.stencil_ref, s.depth_bounds), (&[None, Some(vbs[0]), Some(vbs[1]), None][..], Some([0.5, 0.25, 0.0, 1.0]), Some(0x7f), Some((0.25, 0.75))));
        assert_eq!(s.shading_rate, Some((D3D12_SHADING_RATE(0x5), None)));
        assert_eq!(s.targets.len(), 2);
        assert!(s.targets[0].is_some_and(|t| t.kind == crate::descriptors::RTV && t.resource() == target.number()), "the record as it was at the call");
        assert!(s.targets[1].is_some_and(|t| t.resource() == 0), "the range's second slot: an empty record");
        assert_eq!((s.events, s.marker, s.markers), (vec![marker.to_vec()], b"mark\0".to_vec(), 2));
        // Another root signature leaves no argument set; ending the event pops it.
        let other: ID3D12RootSignature = dev.CreateRootSignature(0, root.bytes()).unwrap();
        (v.SetGraphicsRootSignature)(raw, other.as_raw());
        (v.EndEvent)(raw);
        let s = rig.list.list().unwrap().bound();
        assert!(s.graphics.args.is_empty() && s.compute.args.len() == 2 && s.events.is_empty());
        // A closed list takes no call; a reset starts with nothing set.
        rig.list.Close().unwrap();
        (v.OMSetStencilRef)(raw, 1);
        assert_eq!(rig.list.list().unwrap().bound().stencil_ref, Some(0x7f));
        rig.allocator.Reset().unwrap();
        (v.Reset)(raw, rig.allocator.as_raw(), std::ptr::null_mut());
        let s = rig.list.list().unwrap().bound();
        assert!(s.heaps.is_empty() && s.graphics.root.is_none() && s.viewports.is_empty() && s.stencil_ref.is_none() && s.pipeline.is_none());
        rig.run();
    }
}

#[test]
fn a_pipeline_without_a_root_signature_or_a_stream_is_refused_with_its_reason() {
    unsafe {
        let dev = device();
        let mut p = D3D12_GRAPHICS_PIPELINE_STATE_DESC { SampleMask: u32::MAX, NumRenderTargets: 1, ..Default::default() };
        p.RTVFormats[0] = crate::Win32::Graphics::Dxgi::Common::DXGI_FORMAT(28);
        let e = dev.CreateGraphicsPipelineState::<ID3D12PipelineState>(&p).unwrap_err();
        assert!(e.code() == E_INVALIDARG && e.message().contains("no root signature"), "{e}");
        let e = dev.CreateComputePipelineState::<ID3D12PipelineState>(&D3D12_COMPUTE_PIPELINE_STATE_DESC::default()).unwrap_err();
        assert!(e.code() == E_INVALIDARG && e.message().starts_with("ID3D12Device::CreateComputePipelineState"), "{e}");
        let stream = D3D12_PIPELINE_STATE_STREAM_DESC::default();
        let e = dev.cast::<ID3D12Device2>().unwrap().CreatePipelineState::<ID3D12PipelineState>(&stream).unwrap_err();
        assert!(e.code() == E_INVALIDARG && e.message().contains("no stream"), "{e}");
    }
}

/// The bytes at `at`, `len` of them, against the read-back buffer `back`'s first `len`.
unsafe fn same_as(back: &ID3D12Resource, at: usize, len: usize) -> Option<usize> {
    unsafe {
        let mut p = std::ptr::null_mut();
        back.Map(0, None, Some(&mut p)).unwrap();
        let wrong = std::slice::from_raw_parts(p as *const u8, len).iter().zip(std::slice::from_raw_parts(at as *const u8, len)).position(|(a, b)| a != b);
        back.Unmap(0, None);
        wrong
    }
}

/// The game's memory opened as heaps through Direct3D's own calls, on a card that imports
/// dma-bufs: memory from VirtualAlloc with a part only reserved, and a section (by its handle and
/// by a view's address). A buffer placed at an offset in each reads, in a list's copy, exactly
/// the bytes the processor wrote at that address, the reserved part too once committed and
/// written after the heap was opened; what the card writes there (a copy into it) the processor
/// reads at the address; a line decommitted and committed again while the heap is open reads
/// zero, and what is written there next is what the card reads.
#[test]
fn the_processors_memory_opened_as_a_heap_is_the_bytes_at_its_address_both_ways() {
    unsafe {
        let dev = device();
        let dev3: ID3D12Device3 = dev.cast().unwrap();
        let card = dev.card().clone();
        if !card.takes_dmabuf() {
            println!("skipped: {} imports no dma-buf", card.name());
            return;
        }
        let mut rig = Rig::new(&dev);
        let flags = D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        let placed = |heap: &ID3D12Heap, offset: u64, width: u64| {
            let mut r: Option<ID3D12Resource> = None;
            dev.CreatePlacedResource(heap, offset, &buffer_of(width, flags), D3D12_RESOURCE_STATE_COMMON, None, &mut r).unwrap();
            r.unwrap()
        };
        let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 16 * LINE as u64);
        let up = committed(&dev, D3D12_HEAP_TYPE_UPLOAD, LINE as u64);
        let mut u = std::ptr::null_mut();
        up.Map(0, None, Some(&mut u)).unwrap();
        for (i, b) in std::slice::from_raw_parts_mut(u as *mut u8, LINE).iter_mut().enumerate() {
            *b = !(i as u8) ^ 0x3c;
        }

        // VirtualAlloc: 32 lines reserved, the first 16 committed and written before the open,
        // the other 16 committed and written after it.
        let (at, len) = (0x5600_6000_0000usize, 32 * LINE);
        assert_eq!(VirtualAlloc(Some(at as _), len, MEM_RESERVE, PAGE_READWRITE) as usize, at);
        assert_eq!(VirtualAlloc(Some(at as _), 16 * LINE, MEM_COMMIT, PAGE_READWRITE) as usize, at);
        written(at as *mut u8, 16 * LINE);
        let heap: ID3D12Heap = dev3.OpenExistingHeapFromAddress(at as _).expect("memory with a part only reserved opened as a heap");
        assert_eq!(heap.GetDesc().SizeInBytes, len as u64);
        assert!(crate::card::pinned_bytes() >= len as u64, "its pages are counted as pinned");
        assert_eq!(VirtualAlloc(Some((at + 16 * LINE) as _), 16 * LINE, MEM_COMMIT, PAGE_READWRITE) as usize, at + 16 * LINE);
        written((at + 16 * LINE) as *mut u8, 16 * LINE);
        // A buffer at line 8 of the heap, over both halves.
        let over = placed(&heap, 8 * LINE as u64, 16 * LINE as u64);
        rig.list.CopyBufferRegion(&back, 0, &over, 0, 16 * LINE as u64);
        rig.run();
        assert_eq!(same_as(&back, at + 8 * LINE, 16 * LINE), None, "the card read the bytes at the buffer's address, written before and after the open");
        // The card writes one line of it: the processor reads it at the address.
        rig.list.CopyBufferRegion(&over, LINE as u64, &up, 0, LINE as u64);
        rig.run();
        assert!(std::slice::from_raw_parts((at + 9 * LINE) as *const u8, LINE) == std::slice::from_raw_parts(u as *const u8, LINE), "the processor reads what the card wrote");
        // A line decommitted and committed again under the open heap: zero, then the card reads what is written next.
        VirtualFree((at + 10 * LINE) as *mut c_void, LINE, MEM_DECOMMIT).unwrap();
        assert_eq!(VirtualAlloc(Some((at + 10 * LINE) as _), LINE, MEM_COMMIT, PAGE_READWRITE) as usize, at + 10 * LINE);
        assert!(std::slice::from_raw_parts((at + 10 * LINE) as *const u8, LINE).iter().all(|&b| b == 0), "committed again: zero");
        std::ptr::write_bytes((at + 10 * LINE + 64) as *mut u8, 0x5a, 64);
        rig.list.CopyBufferRegion(&back, 0, &over, 0, 16 * LINE as u64);
        rig.run();
        assert_eq!(same_as(&back, at + 8 * LINE, 16 * LINE), None, "the card reads the line committed again as the processor sees it");
        drop((over, heap));
        VirtualFree(at as *mut c_void, 0, MEM_RELEASE).unwrap();

        // A section of 8 lines, by its handle and by a view's address.
        let section = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, 8 * LINE as u32, None).unwrap();
        let view = MapViewOfFile(section, FILE_MAP_ALL_ACCESS, 0, 0, 0).Value as usize;
        written(view as *mut u8, 8 * LINE);
        let by_handle: ID3D12Heap = dev3.OpenExistingHeapFromFileMapping(section).expect("a section opened as a heap");
        let by_view: ID3D12Heap = dev3.OpenExistingHeapFromAddress(view as _).expect("a section's view opened as a heap");
        for heap in [&by_handle, &by_view] {
            let over = placed(heap, 2 * LINE as u64, 4 * LINE as u64);
            rig.list.CopyBufferRegion(&back, 0, &over, 0, 4 * LINE as u64);
            rig.run();
            assert_eq!(same_as(&back, view + 2 * LINE, 4 * LINE), None, "the card read the section's bytes at the buffer's offset");
        }
        let over = placed(&by_handle, 4 * LINE as u64, LINE as u64);
        rig.list.CopyBufferRegion(&over, 0, &up, 0, LINE as u64);
        rig.run();
        assert!(std::slice::from_raw_parts((view + 4 * LINE) as *const u8, LINE) == std::slice::from_raw_parts(u as *const u8, LINE), "the processor reads in its view what the card wrote in the section");
        drop((over, by_handle, by_view));
        UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: view as *mut c_void }).unwrap();
        CloseHandle(section).unwrap();
        println!("{}: processor memory and a section opened as heaps, read and written by the card", card.name());
    }
}
