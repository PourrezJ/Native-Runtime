//! DXGI's formats against Vulkan's: the table between the two, what the card says a format
//! may be used for in Direct3D's own words (D3D12_FEATURE_FORMAT_SUPPORT), and the layout of a
//! texture's bytes in a buffer (GetCopyableFootprints), which is arithmetic and needs no card.
//!
//! The table holds the formats that have a Vulkan format of the same bytes: a format not in
//! it is not known here, and a question about it says so rather than guess. Left out on
//! purpose, since their Vulkan counterpart is not the same bytes or needs a channel remapped
//! in a view (views are not made yet): B8G8R8X8 (88, 92, 93), the 4:2:2 packed formats (68,
//! 69), R1 (66), the XR-bias format (89) and the video formats (100 and up, but B4G4R4A4).
//! A8_UNORM (65) is Vulkan's A8_UNORM_KHR where the card has it (VK_KHR_maintenance5 and the
//! format's sampling, target and blending features: [`a8_native`]): its one channel is alpha
//! when sampled, written by a pixel program, blended and cleared, as Direct3D's. On a card
//! without it, one byte per texel in R8_UNORM: it can be made, copied and sized, a view reads
//! the byte as alpha, but it is said to support nothing a view would be needed for, and a
//! pipeline that targets it is refused (its program's alpha would land in red).

use crate::Win32::Graphics::Direct3D12::*;
use crate::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use vk::ash::vk as raw;

/// What the numbers in a format's texels are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Numbers {
    /// Normalised or floating: a clear's colour is given as floats.
    Float,
    Uint,
    Sint,
    /// A depth format (with or without stencil), or a view of one of its planes.
    Depth,
}

/// One DXGI format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Info {
    /// The Vulkan format of the same bytes; for a typeless format, the one a picture of it is
    /// made as (its family's first, which every member of the family can be viewed from).
    pub vk: raw::Format,
    /// The typeless format of its family (itself for a typeless one; 0: it has no family).
    pub family: i32,
    pub typeless: bool,
    /// Bytes of one block, and the block's size in texels (1 by 1 for a format not compressed).
    pub bytes: u32,
    pub block: (u32, u32),
    pub numbers: Numbers,
    /// Encoded with the sRGB curve.
    pub srgb: bool,
    /// Depth and stencil in two planes (the two depth-stencil families).
    pub planes: u32,
}

/// The table: a DXGI format's number to what it is.
pub(crate) fn info(format: DXGI_FORMAT) -> Option<Info> {
    use raw::Format as F;
    use Numbers::*;
    // (Vulkan format, family, bytes, numbers): a plain format, one texel a block.
    let plain = |vk: F, family: i32, bytes: u32, numbers: Numbers| Info { vk, family, typeless: format.0 == family, bytes, block: (1, 1), numbers, srgb: false, planes: 1 };
    let srgb = |i: Info| Info { srgb: true, ..i };
    let block = |vk: F, family: i32, bytes: u32| Info { vk, family, typeless: format.0 == family, bytes, block: (4, 4), numbers: Float, srgb: false, planes: 1 };
    let two_planes = |i: Info| Info { planes: 2, ..i };
    Some(match format.0 {
        1 | 2 => plain(F::R32G32B32A32_SFLOAT, 1, 16, Float),
        3 => plain(F::R32G32B32A32_UINT, 1, 16, Uint),
        4 => plain(F::R32G32B32A32_SINT, 1, 16, Sint),
        5 | 6 => plain(F::R32G32B32_SFLOAT, 5, 12, Float),
        7 => plain(F::R32G32B32_UINT, 5, 12, Uint),
        8 => plain(F::R32G32B32_SINT, 5, 12, Sint),
        9 | 10 => plain(F::R16G16B16A16_SFLOAT, 9, 8, Float),
        11 => plain(F::R16G16B16A16_UNORM, 9, 8, Float),
        12 => plain(F::R16G16B16A16_UINT, 9, 8, Uint),
        13 => plain(F::R16G16B16A16_SNORM, 9, 8, Float),
        14 => plain(F::R16G16B16A16_SINT, 9, 8, Sint),
        15 | 16 => plain(F::R32G32_SFLOAT, 15, 8, Float),
        17 => plain(F::R32G32_UINT, 15, 8, Uint),
        18 => plain(F::R32G32_SINT, 15, 8, Sint),
        // Depth 32 with stencil 8: the typeless form, the depth-stencil form, and the two views of one plane each.
        19..=22 => two_planes(plain(F::D32_SFLOAT_S8_UINT, 19, 8, Depth)),
        23 | 24 => plain(F::A2B10G10R10_UNORM_PACK32, 23, 4, Float),
        25 => plain(F::A2B10G10R10_UINT_PACK32, 23, 4, Uint),
        26 => plain(F::B10G11R11_UFLOAT_PACK32, 0, 4, Float),
        27 | 28 => plain(F::R8G8B8A8_UNORM, 27, 4, Float),
        29 => srgb(plain(F::R8G8B8A8_SRGB, 27, 4, Float)),
        30 => plain(F::R8G8B8A8_UINT, 27, 4, Uint),
        31 => plain(F::R8G8B8A8_SNORM, 27, 4, Float),
        32 => plain(F::R8G8B8A8_SINT, 27, 4, Sint),
        33 | 34 => plain(F::R16G16_SFLOAT, 33, 4, Float),
        35 => plain(F::R16G16_UNORM, 33, 4, Float),
        36 => plain(F::R16G16_UINT, 33, 4, Uint),
        37 => plain(F::R16G16_SNORM, 33, 4, Float),
        38 => plain(F::R16G16_SINT, 33, 4, Sint),
        39 | 41 => plain(F::R32_SFLOAT, 39, 4, Float),
        40 => plain(F::D32_SFLOAT, 39, 4, Depth),
        42 => plain(F::R32_UINT, 39, 4, Uint),
        43 => plain(F::R32_SINT, 39, 4, Sint),
        // Depth 24 with stencil 8, as 19..=22.
        44..=47 => two_planes(plain(F::D24_UNORM_S8_UINT, 44, 4, Depth)),
        48 | 49 => plain(F::R8G8_UNORM, 48, 2, Float),
        50 => plain(F::R8G8_UINT, 48, 2, Uint),
        51 => plain(F::R8G8_SNORM, 48, 2, Float),
        52 => plain(F::R8G8_SINT, 48, 2, Sint),
        53 | 54 => plain(F::R16_SFLOAT, 53, 2, Float),
        55 => plain(F::D16_UNORM, 53, 2, Depth),
        56 => plain(F::R16_UNORM, 53, 2, Float),
        57 => plain(F::R16_UINT, 53, 2, Uint),
        58 => plain(F::R16_SNORM, 53, 2, Float),
        59 => plain(F::R16_SINT, 53, 2, Sint),
        60 | 61 => plain(F::R8_UNORM, 60, 1, Float),
        62 => plain(F::R8_UINT, 60, 1, Uint),
        63 => plain(F::R8_SNORM, 60, 1, Float),
        64 => plain(F::R8_SINT, 60, 1, Sint),
        65 => plain(if a8_native() { F::A8_UNORM_KHR } else { F::R8_UNORM }, 0, 1, Float),
        67 => plain(F::E5B9G9R9_UFLOAT_PACK32, 0, 4, Float),
        70 | 71 => block(F::BC1_RGBA_UNORM_BLOCK, 70, 8),
        72 => srgb(block(F::BC1_RGBA_SRGB_BLOCK, 70, 8)),
        73 | 74 => block(F::BC2_UNORM_BLOCK, 73, 16),
        75 => srgb(block(F::BC2_SRGB_BLOCK, 73, 16)),
        76 | 77 => block(F::BC3_UNORM_BLOCK, 76, 16),
        78 => srgb(block(F::BC3_SRGB_BLOCK, 76, 16)),
        79 | 80 => block(F::BC4_UNORM_BLOCK, 79, 8),
        81 => block(F::BC4_SNORM_BLOCK, 79, 8),
        82 | 83 => block(F::BC5_UNORM_BLOCK, 82, 16),
        84 => block(F::BC5_SNORM_BLOCK, 82, 16),
        85 => plain(F::R5G6B5_UNORM_PACK16, 0, 2, Float),
        86 => plain(F::A1R5G5B5_UNORM_PACK16, 0, 2, Float),
        87 | 90 => plain(F::B8G8R8A8_UNORM, 90, 4, Float),
        91 => srgb(plain(F::B8G8R8A8_SRGB, 90, 4, Float)),
        94 | 95 => block(F::BC6H_UFLOAT_BLOCK, 94, 16),
        96 => block(F::BC6H_SFLOAT_BLOCK, 94, 16),
        97 | 98 => block(F::BC7_UNORM_BLOCK, 97, 16),
        99 => srgb(block(F::BC7_SRGB_BLOCK, 97, 16)),
        115 => plain(F::A4R4G4B4_UNORM_PACK16, 0, 2, Float),
        _ => return None,
    })
}

/// Whether the card has Direct3D's A8_UNORM as a format of its own (VK_KHR_maintenance5's
/// A8_UNORM_KHR, sampled with filtering, a colour target, blended and copied); asked once.
pub(crate) fn a8_native() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        use raw::FormatFeatureFlags as V;
        let Ok(card) = crate::card::shared() else { return false };
        let need = V::SAMPLED_IMAGE | V::SAMPLED_IMAGE_FILTER_LINEAR | V::COLOR_ATTACHMENT | V::COLOR_ATTACHMENT_BLEND | V::TRANSFER_SRC | V::TRANSFER_DST;
        card.enabled().maintenance5 && card.format_properties(raw::Format::A8_UNORM_KHR).optimal_tiling_features.contains(need)
    })
}

/// DXGI's numbers used below by name.
const R32_TYPELESS: i32 = 39;
const R16_TYPELESS: i32 = 53;
const R8_TYPELESS: i32 = 60;
const A8_UNORM: i32 = 65;

/// The Vulkan format a texture of DXGI format `format` is made as. A typeless format that has
/// a depth member is a depth picture when the texture is to be a depth-stencil target (R32
/// typeless is then D32, R16 typeless D16), since Vulkan has no view of a colour picture as
/// depth; else the table's.
pub(crate) fn image_format(format: DXGI_FORMAT, flags: D3D12_RESOURCE_FLAGS) -> Option<raw::Format> {
    let i = info(format)?;
    let depth = flags.contains(D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL);
    Some(match format.0 {
        R32_TYPELESS if depth => raw::Format::D32_SFLOAT,
        R16_TYPELESS if depth => raw::Format::D16_UNORM,
        _ => i.vk,
    })
}

/// The planes of a Vulkan format, as aspects.
pub(crate) fn aspects(format: raw::Format) -> raw::ImageAspectFlags {
    use raw::Format as F;
    match format {
        F::D32_SFLOAT_S8_UINT | F::D24_UNORM_S8_UINT | F::D16_UNORM_S8_UINT => raw::ImageAspectFlags::DEPTH | raw::ImageAspectFlags::STENCIL,
        F::D32_SFLOAT | F::D16_UNORM | F::X8_D24_UNORM_PACK32 => raw::ImageAspectFlags::DEPTH,
        F::S8_UINT => raw::ImageAspectFlags::STENCIL,
        _ => raw::ImageAspectFlags::COLOR,
    }
}

/// Direct3D's support bits (d3d12.h's D3D12_FORMAT_SUPPORT1 and 2), by their numbers.
mod bits {
    pub const BUFFER: i32 = 0x1;
    pub const IA_VERTEX_BUFFER: i32 = 0x2;
    pub const IA_INDEX_BUFFER: i32 = 0x4;
    pub const TEXTURE1D: i32 = 0x10;
    pub const TEXTURE2D: i32 = 0x20;
    pub const TEXTURE3D: i32 = 0x40;
    pub const TEXTURECUBE: i32 = 0x80;
    pub const SHADER_LOAD: i32 = 0x100;
    pub const SHADER_SAMPLE: i32 = 0x200;
    pub const SHADER_SAMPLE_COMPARISON: i32 = 0x400;
    pub const MIP: i32 = 0x1000;
    pub const RENDER_TARGET: i32 = 0x4000;
    pub const BLENDABLE: i32 = 0x8000;
    pub const DEPTH_STENCIL: i32 = 0x1_0000;
    pub const MULTISAMPLE_RESOLVE: i32 = 0x4_0000;
    pub const CAST_WITHIN_BIT_LAYOUT: i32 = 0x10_0000;
    pub const MULTISAMPLE_RENDERTARGET: i32 = 0x20_0000;
    pub const MULTISAMPLE_LOAD: i32 = 0x40_0000;
    pub const SHADER_GATHER: i32 = 0x80_0000;
    pub const TYPED_UNORDERED_ACCESS_VIEW: i32 = 0x200_0000;
    pub const SHADER_GATHER_COMPARISON: i32 = 0x400_0000;
    pub const UAV_TYPED_LOAD: i32 = 0x40;
    pub const UAV_TYPED_STORE: i32 = 0x80;
    pub const OUTPUT_MERGER_LOGIC_OP: i32 = 0x100;
}

/// What the card allows a DXGI format, in Direct3D's bits (Support1, Support2), each from
/// what Vulkan says of the format's Vulkan counterpart; None for a format not in the table.
/// A bit with no mapping written here is left clear.
///
/// From the format's features for pictures (optimal tiling):
/// - TEXTURE1D, TEXTURE2D, TEXTURE3D, TEXTURECUBE: the card makes a sampled picture of the
///   format in that shape (vkGetPhysicalDeviceImageFormatProperties);
/// - SHADER_LOAD and MIP: SAMPLED_IMAGE; SHADER_SAMPLE and SHADER_GATHER: also filtered
///   linearly (SAMPLED_IMAGE_FILTER_LINEAR); for a depth format SHADER_SAMPLE_COMPARISON and
///   SHADER_GATHER_COMPARISON in their place, when sampled;
/// - RENDER_TARGET: COLOR_ATTACHMENT; BLENDABLE: COLOR_ATTACHMENT_BLEND; and the logic
///   operation at the output (Support2) for an integer or normalised target where the card
///   has logicOp;
/// - DEPTH_STENCIL: DEPTH_STENCIL_ATTACHMENT, for the depth-stencil forms themselves (D32,
///   D24S8, D16, D32S8), not their typeless or one-plane forms, as Direct3D says it;
/// - MULTISAMPLE_RENDERTARGET: the card makes a multisampled target of it;
///   MULTISAMPLE_LOAD: and it is sampled; MULTISAMPLE_RESOLVE: and it is a colour format
///   that is not integer (vkCmdResolveImage's rule);
/// - TYPED_UNORDERED_ACCESS_VIEW and UAV_TYPED_STORE: STORAGE_IMAGE; UAV_TYPED_LOAD: also
///   one of the three formats every card reads (R32 float, uint, sint) or the card's
///   shaderStorageImageExtendedFormats, which makes Direct3D's listed formats readable.
/// From its features for buffers: BUFFER: UNIFORM_TEXEL_BUFFER; IA_VERTEX_BUFFER:
/// VERTEX_BUFFER; IA_INDEX_BUFFER: the two index formats (R16 and R32 uint) on every card.
/// CAST_WITHIN_BIT_LAYOUT: the format has a typeless family here (a picture of the family is
/// made with Vulkan's mutable format, so any member can view it).
/// A typeless format answers its shapes and the cast bit only (nothing reads or writes
/// through a typeless view), as does A8_UNORM (see the module's text). DISPLAY and
/// BACK_BUFFER_CAST are left clear: they are a window's surface's to say, and none is asked
/// here.
pub(crate) fn support(card: &vk::Card, format: DXGI_FORMAT) -> Option<(i32, i32)> {
    use raw::FormatFeatureFlags as V;
    let i = info(format)?;
    // The depth-stencil forms themselves are asked as what they are; a typeless or one-plane
    // form of a depth family as the family's depth format too (its bytes are that picture's).
    let vk_format = match format.0 {
        40 => raw::Format::D32_SFLOAT,
        55 => raw::Format::D16_UNORM,
        _ => i.vk,
    };
    let p = card.format_properties(vk_format);
    let (tex, buf) = (p.optimal_tiling_features, p.buffer_features);
    let depth = i.numbers == Numbers::Depth;
    let attachment = if depth { raw::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT } else { raw::ImageUsageFlags::COLOR_ATTACHMENT };
    let shape = |ty: raw::ImageType, flags: raw::ImageCreateFlags| tex.contains(V::SAMPLED_IMAGE) && card.image_format_properties(vk_format, ty, raw::ImageUsageFlags::SAMPLED | raw::ImageUsageFlags::TRANSFER_DST, flags).is_some();
    let (mut s1, mut s2) = (0, 0);
    let mut set = |on: bool, bit: i32| {
        if on {
            s1 |= bit
        }
    };
    set(shape(raw::ImageType::TYPE_1D, raw::ImageCreateFlags::empty()), bits::TEXTURE1D);
    set(shape(raw::ImageType::TYPE_2D, raw::ImageCreateFlags::empty()), bits::TEXTURE2D);
    set(shape(raw::ImageType::TYPE_3D, raw::ImageCreateFlags::empty()), bits::TEXTURE3D);
    set(shape(raw::ImageType::TYPE_2D, raw::ImageCreateFlags::CUBE_COMPATIBLE), bits::TEXTURECUBE);
    set(i.family != 0, bits::CAST_WITHIN_BIT_LAYOUT);
    if i.typeless || (format.0 == A8_UNORM && !a8_native()) {
        return Some((s1, 0));
    }
    let sampled = tex.contains(V::SAMPLED_IMAGE);
    let linear = tex.contains(V::SAMPLED_IMAGE_FILTER_LINEAR);
    // A one-plane view of a depth family reads; only the depth-stencil forms are targets.
    let ds_form = matches!(format.0, 20 | 40 | 45 | 55);
    let stencil_view = matches!(format.0, 22 | 47);
    set(sampled, bits::SHADER_LOAD | bits::MIP);
    set(sampled && linear && !depth, bits::SHADER_SAMPLE | bits::SHADER_GATHER);
    set(sampled && depth && !stencil_view, bits::SHADER_SAMPLE_COMPARISON | bits::SHADER_GATHER_COMPARISON);
    set(!depth && tex.contains(V::COLOR_ATTACHMENT), bits::RENDER_TARGET);
    set(!depth && tex.contains(V::COLOR_ATTACHMENT_BLEND), bits::BLENDABLE);
    set(ds_form && tex.contains(V::DEPTH_STENCIL_ATTACHMENT), bits::DEPTH_STENCIL);
    let target = if depth { ds_form && tex.contains(V::DEPTH_STENCIL_ATTACHMENT) } else { tex.contains(V::COLOR_ATTACHMENT) };
    let many = target && card.image_format_properties(vk_format, raw::ImageType::TYPE_2D, attachment, raw::ImageCreateFlags::empty()).is_some_and(|p| p.sample_counts.intersects(raw::SampleCountFlags::TYPE_2 | raw::SampleCountFlags::TYPE_4 | raw::SampleCountFlags::TYPE_8));
    set(many, bits::MULTISAMPLE_RENDERTARGET);
    set(many && sampled, bits::MULTISAMPLE_LOAD);
    set(many && !depth && i.numbers == Numbers::Float, bits::MULTISAMPLE_RESOLVE);
    let storage = !depth && tex.contains(V::STORAGE_IMAGE);
    set(storage, bits::TYPED_UNORDERED_ACCESS_VIEW);
    set(buf.contains(V::UNIFORM_TEXEL_BUFFER), bits::BUFFER);
    set(buf.contains(V::VERTEX_BUFFER), bits::IA_VERTEX_BUFFER);
    set(matches!(format.0, 42 | 57), bits::IA_INDEX_BUFFER);
    if storage {
        s2 |= bits::UAV_TYPED_STORE;
        if matches!(format.0, 41..=43) || card.facts().core.shader_storage_image_extended_formats == raw::TRUE {
            s2 |= bits::UAV_TYPED_LOAD;
        }
    }
    if s1 & bits::RENDER_TARGET != 0 && card.facts().core.logic_op == raw::TRUE && (i.numbers != Numbers::Float || !matches!(i.vk, raw::Format::R32G32B32A32_SFLOAT | raw::Format::R32G32B32_SFLOAT | raw::Format::R16G16B16A16_SFLOAT | raw::Format::R32G32_SFLOAT | raw::Format::R16G16_SFLOAT | raw::Format::R32_SFLOAT | raw::Format::R16_SFLOAT | raw::Format::B10G11R11_UFLOAT_PACK32 | raw::Format::E5B9G9R9_UFLOAT_PACK32)) {
        s2 |= bits::OUTPUT_MERGER_LOGIC_OP;
    }
    Some((s1, s2))
}

/// The levels a texture of this size has when its description asks for all of them (0).
pub(crate) fn full_chain(width: u64, height: u32, depth: u32) -> u16 {
    (64 - (width.max(height as u64).max(depth as u64).max(1)).leading_zeros()) as u16
}

/// A texture's description with what Direct3D fills in: the level count when 0 was given.
pub(crate) fn resolved(desc: &D3D12_RESOURCE_DESC) -> D3D12_RESOURCE_DESC {
    let mut d = *desc;
    if d.Dimension != D3D12_RESOURCE_DIMENSION_BUFFER && d.MipLevels == 0 {
        d.MipLevels = full_chain(d.Width, d.Height, if d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D { d.DepthOrArraySize as u32 } else { 1 });
    }
    d
}

/// How many array layers, and how many planes, a texture has: (layers, planes).
pub(crate) fn layers_planes(desc: &D3D12_RESOURCE_DESC) -> (u32, u32) {
    let layers = if desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D { 1 } else { desc.DepthOrArraySize.max(1) as u32 };
    (layers, info(desc.Format).map_or(1, |i| i.planes))
}

/// A subresource's index as (level, layer, plane), by Direct3D's rule:
/// index = level + layer * levels + plane * levels * layers. None past the texture's last.
pub(crate) fn subresource(desc: &D3D12_RESOURCE_DESC, index: u32) -> Option<(u32, u32, u32)> {
    let d = resolved(desc);
    let (levels, (layers, planes)) = (d.MipLevels as u32, layers_planes(&d));
    (index < levels * layers * planes).then(|| (index % levels, index / levels % layers, index / (levels * layers)))
}

/// One subresource as it lies in a buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Footprint {
    pub offset: u64,
    pub format: DXGI_FORMAT,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub row_pitch: u32,
    pub rows: u32,
    pub row_bytes: u64,
}

/// GetCopyableFootprints' arithmetic: where `count` subresources from `first` lie in a buffer
/// from `base`, and the bytes they take together. Direct3D's rule:
/// - a level's width and height are the texture's halved per level (at least 1), then rounded
///   up to whole blocks for a compressed format;
/// - a row is the level's blocks across times the block's bytes; rows are laid 256 bytes
///   apart at least (the row pitch is the row rounded up to 256);
/// - a subresource takes pitch * (rows * depth - 1) + one row, and each starts on a 512-byte
///   line counted from the first one's start (`base` is added after, and not rounded);
/// - of a depth-stencil format, the depth plane is copied as R32 typeless (four bytes) and
///   the stencil plane as R8 typeless (one byte);
/// - the total is from the first one's start to the last one's end.
/// A buffer is one subresource of one row, its width in bytes. None for a description that is
/// nothing's, a format not in the table, or subresources the texture has not: Direct3D then
/// writes all ones.
pub(crate) fn footprints(desc: &D3D12_RESOURCE_DESC, first: u32, count: u32, base: u64) -> Option<(Vec<Footprint>, u64)> {
    if desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER {
        if first != 0 || count > 1 || desc.Width > u32::MAX as u64 {
            return None;
        }
        let one = Footprint { offset: base, format: DXGI_FORMAT(0), width: desc.Width as u32, height: 1, depth: 1, row_pitch: desc.Width as u32, rows: 1, row_bytes: desc.Width };
        return Some((vec![one; count as usize], if count == 0 { 0 } else { desc.Width }));
    }
    if ![D3D12_RESOURCE_DIMENSION_TEXTURE1D, D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_DIMENSION_TEXTURE3D].contains(&desc.Dimension) || desc.Width == 0 || desc.Height == 0 || desc.DepthOrArraySize == 0 {
        return None;
    }
    let d = resolved(desc);
    let i = info(d.Format)?;
    let (mut out, mut offset, mut total) = (Vec::with_capacity(count as usize), 0u64, 0u64);
    for index in first..first.checked_add(count)? {
        let (level, _, plane) = subresource(&d, index)?;
        // The plane's own format and texel: a depth-stencil format's planes are copied as R32 and R8.
        let (format, bytes) = match (i.planes, plane) {
            (2, 0) => (DXGI_FORMAT(R32_TYPELESS), 4),
            (2, _) => (DXGI_FORMAT(R8_TYPELESS), 1),
            _ => (d.Format, i.bytes),
        };
        let width = ((d.Width >> level).max(1) as u32).next_multiple_of(i.block.0);
        let height = (d.Height >> level).max(1).next_multiple_of(i.block.1);
        let depth = if d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D { (d.DepthOrArraySize as u32 >> level).max(1) } else { 1 };
        let rows = height / i.block.1;
        let row_bytes = (width / i.block.0) as u64 * bytes as u64;
        let row_pitch = row_bytes.next_multiple_of(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT as u64);
        out.push(Footprint { offset: base + offset, format, width, height, depth, row_pitch: u32::try_from(row_pitch).ok()?, rows, row_bytes });
        total = offset + row_pitch * (rows as u64 * depth as u64 - 1) + row_bytes;
        offset = total.next_multiple_of(D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT as u64);
    }
    Some((out, total))
}

/// A colour between the sRGB curve and linear light, one channel.
pub(crate) fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
pub(crate) fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}
