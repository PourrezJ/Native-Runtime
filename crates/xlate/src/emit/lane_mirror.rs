//! Lane arrays: VGPRs whose lanes the program reads or writes by lane number (`v_readlane_b32`,
//! `v_writelane_b32`) where not every lane of the wave runs.
//!
//! The console reads and writes a lane by number whatever EXEC holds (RDNA ISA guide 12.12;
//! `shader::compute::spill` follows it too): the compiler keeps values in the lanes of a VGPR
//! (a short stack, a table indexed by a computed lane) and writes lane 6 while only lane 4 runs.
//! The host has no such access: a lane write is the named lane's own select, which a thread
//! that does not run the code never makes, and a lane read (`WaveReadLaneAt`,
//! `OpGroupNonUniformShuffle`) of an invocation that does not run is undefined (RADV gives what
//! that lane's register last held, from any earlier program). The laser shadow tracer
//! (`deferred_tiled:CS_LaserLightShadowRaytracing`) walked garbage nodes for milliseconds that
//! way, its time varying from launch to launch.
//!
//! So a lane array is kept where every lane can be reached, as the console keeps it: one LDS
//! dword per (wave, register, lane), past the program's own LDS (which its accesses never pass,
//! `Shader::program_lds_dwords`). Every write of such a register stores the lane's new value
//! there ([`Lower::mirror_writes`], after each instruction, at the one place every instruction
//! passes); a lane write also stores the named lane's dword (one running lane does) and is no
//! longer held back by EXEC within the block; a lane read loads the named lane's dword after a
//! group-shared fence. The registers' values on entry are stored first. A lane that never ran
//! keeps what it had, as on the console.
//!
//! Which registers ([`hazards`]): those a lane write writes, or a lane read reads, in a block not
//! every lane runs (`all_lane_blocks`), outside whole-wave sections; reads of what a whole-wave
//! section left are the section's own (`wave`), and a read of the first lane that runs
//! (`s_ff1` of EXEC or of a mask ANDed with it, the compiler's loop over the lanes' distinct
//! values) reads a lane that runs. Then every lane read and write of them, and every
//! write, goes through the copy. A program in a form this does not follow keeps its translation
//! and is refused by name in the census ([`take_lane_census`]): a console wave split over host
//! waves, the group form, a stage other than compute, a host wave not the console's, a lane
//! array written in a whole-wave section, VGPRs indexed through M0, more than 32 KiB of LDS.

use std::collections::{BTreeSet, HashMap};

use super::super::bitcode::{Attr, Bin, V};
use super::super::wave::Section;
use super::{Lower, MaskData, Why, all_lane_blocks};
use crate::gfx10::{Fields, Operand};
use crate::ir::{Program, Reg};
use crate::structure::Structured;

/// The LDS copy of a program's lane arrays.
pub(super) struct Mirror {
    /// Its first LDS dword.
    base: u32,
    /// The registers, in order: register `regs[k]` is row `k` of a wave's block.
    regs: Vec<u8>,
    /// The console's wave size.
    wave: u32,
    /// The first dword of this thread's wave (made in the entry block).
    row: Option<V>,
    /// Registers a write of which has no value here: a read of one by lane number gives why.
    poison: HashMap<u8, Why>,
}

/// What one translation found of reads of other lanes where not every lane runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LaneCensus {
    /// The hardware stage (`Cs`, `Ps`, ...).
    pub stage: String,
    /// The lane arrays (VGPR numbers).
    pub regs: Vec<u8>,
    /// Why they keep the translation without the copy (None: kept in LDS, or none).
    pub refused: Option<&'static str>,
    /// Other reads of other lanes in blocks not every lane runs, outside whole-wave sections:
    /// `ds_bpermute_b32`, `ds_swizzle_b32`, DPP operands, `v_permlane16`/`v_permlanex16`.
    pub bpermute: u32,
    pub swizzle: u32,
    pub dpp: u32,
    pub permlane: u32,
    /// Lane reads in such blocks of the first running lane (`s_ff1` of a mask ANDed with EXEC,
    /// or of EXEC, in the same block with EXEC unchanged since): a lane that runs, left as they
    /// are.
    pub first_lane: u32,
}

thread_local! {
    static CENSUS: std::cell::RefCell<Option<LaneCensus>> = const { std::cell::RefCell::new(None) };
}

/// What the last lowering on this thread found ([`LaneCensus`]), taken.
pub fn take_lane_census() -> Option<LaneCensus> {
    CENSUS.with(|c| c.borrow_mut().take())
}

/// The LDS dwords a host program may have (Direct3D 12's 32 KiB of group-shared memory).
const LDS_DWORDS: u32 = 8192;

/// Whether the `v_readlane_b32` at instruction `i` of `block` reads the first lane that runs
/// there: its lane is `s_ff1_i32` of EXEC, or of a mask ANDed with EXEC, made in the block with
/// EXEC unchanged since (the compiler's loop over the lanes' distinct values).
fn first_running_lane(block: &crate::ir::Block, i: usize) -> bool {
    use crate::ir::EXEC;
    let insts = &block.insts;
    let Fields::Valu(v) = &insts[i].fields else { return false };
    let Some(&Operand::Scalar { code, .. }) = v.src.get(1) else { return false };
    let Some(lane) = insts[i].read(Reg::S(code)) else { return false };
    // the instruction before `at` that writes `value`, with EXEC unchanged from it to `i`
    let def = |value, at: usize| {
        let d = (0..at).rev().find(|&j| insts[j].writes.iter().any(|w| w.1 == value))?;
        (d + 1..i).all(|j| insts[j].write(Reg::S(EXEC)).is_none()).then_some(d)
    };
    let Some(f) = def(lane, i) else { return false };
    if !matches!(insts[f].name(), "s_ff1_i32_b32" | "s_ff1_i32_b64") {
        return false;
    }
    let Some(&(reg, mask)) = insts[f].reads.first() else { return false };
    if reg == Reg::S(EXEC) {
        return true;
    }
    def(mask, f).is_some_and(|a| matches!(insts[a].name(), "s_and_b32" | "s_and_b64") && insts[a].read(Reg::S(EXEC)).is_some())
}

fn in_section(sections: &HashMap<usize, HashMap<usize, Section>>, b: usize, i: usize) -> bool {
    sections.get(&b).is_some_and(|s| s.iter().any(|(&start, sec)| i > start && i < sec.end))
}

/// The lane arrays of `p` and the other reads of other lanes, where not every lane runs (the
/// module notes). Without the blocks' lane facts (an indirect exit) every block counts as one
/// not every lane runs.
pub(super) fn hazards(p: &Program, st: &Structured, sections: &HashMap<usize, HashMap<usize, Section>>) -> LaneCensus {
    let all = all_lane_blocks(st).unwrap_or_default();
    let mut regs = BTreeSet::new();
    let mut c = LaneCensus::default();
    for (b, block) in p.blocks.iter().enumerate() {
        if all.get(b).copied().unwrap_or(false) {
            continue;
        }
        for (i, inst) in block.insts.iter().enumerate() {
            if in_section(sections, b, i) {
                continue;
            }
            let name = inst.name();
            match (&inst.fields, name) {
                (Fields::Valu(v), "v_writelane_b32") => {
                    if let Some(Operand::Vector { reg, .. }) = v.dst {
                        regs.insert(reg);
                    }
                }
                (Fields::Valu(v), "v_readlane_b32") => {
                    // (one lane of what a whole-wave section left is the section's)
                    let from_section = inst.writes.first().is_some_and(|&(_, w)| {
                        sections.get(&b).is_some_and(|s| s.values().any(|sec| sec.end < i && sec.reads.contains_key(&w)))
                    });
                    if from_section {
                        continue;
                    }
                    if first_running_lane(block, i) {
                        c.first_lane += 1;
                    } else if let Some(&Operand::Vector { reg, .. }) = v.src.first() {
                        regs.insert(reg);
                    }
                }
                (_, "ds_bpermute_b32") => c.bpermute += 1,
                (_, "ds_swizzle_b32") => c.swizzle += 1,
                (_, "v_permlane16_b32" | "v_permlanex16_b32") => c.permlane += 1,
                (Fields::Valu(v), _) if v.dpp.is_some() => c.dpp += 1,
                _ => {}
            }
        }
    }
    c.regs = regs.into_iter().collect();
    c
}

impl<'a> Lower<'a> {
    /// After the whole-wave sections are found and before anything is lowered: the lane arrays,
    /// their LDS (or why not), noted for the census.
    pub(super) fn lane_arrays(&mut self) {
        let mut c = hazards(self.x.p, self.x.st, &self.sections);
        c.stage = format!("{:?}", self.x.native.stage);
        if !c.regs.is_empty() {
            match self.mirror_refusal(&c.regs) {
                Ok(need) => {
                    let wave = if self.x.p.wave64 { 64 } else { 32 };
                    self.mirror = Some(Mirror { base: self.s.lds_dwords, regs: c.regs.clone(), wave, row: None, poison: HashMap::new() });
                    self.s.lds_dwords += need;
                }
                Err(why) => c.refused = Some(why),
            }
        }
        CENSUS.with(|x| *x.borrow_mut() = Some(c));
    }

    /// The LDS dwords the copy of `regs` needs, or why the program keeps its translation.
    fn mirror_refusal(&self, regs: &[u8]) -> Result<u32, Why> {
        let p = self.x.p;
        if self.s.threads.is_none() || self.s.mesh.is_some() || self.s.geometry.is_some() || self.s.pixel || self.mask_data != MaskData::Console {
            return Err("a lane array outside compute");
        }
        if self.tpl.is_some() || self.exchange.is_some() || self.halves.is_some() || self.split_lds {
            return Err("a lane array in a console wave of several host waves");
        }
        if self.s.group_lanes.is_some() {
            return Err("a lane array in the group form");
        }
        let wave = if p.wave64 { 64 } else { 32 };
        if self.s.wave_size != Some(wave) {
            return Err("a lane array where the host wave is not the console's");
        }
        if p.blocks.iter().flat_map(|b| &b.insts).any(|i| i.name().starts_with("v_movrel")) {
            return Err("a lane array with VGPRs indexed through M0");
        }
        for (b, block) in p.blocks.iter().enumerate() {
            for (i, inst) in block.insts.iter().enumerate() {
                if in_section(&self.sections, b, i) && inst.writes.iter().any(|&(r, _)| matches!(r, Reg::V(n) if regs.contains(&n))) {
                    return Err("a lane array written in a whole-wave section");
                }
            }
        }
        let group: u32 = self.s.threads.expect("compute").iter().product();
        let need = regs.len() as u32 * wave * group.div_ceil(wave);
        if self.s.lds_dwords + need > LDS_DWORDS {
            return Err("a lane array past 32 KiB of LDS");
        }
        Ok(need)
    }

    /// Row `k` (register `regs[k]`) of this thread's wave, the dword of lane `lane`.
    fn mirror_ptr(&mut self, k: usize, lane: V) -> V {
        let m = self.mirror.as_ref().expect("a lane array");
        let (base, rows, wave, row) = (m.base, m.regs.len() as u32, m.wave, m.row);
        let row = match row {
            Some(r) => r,
            None => {
                // (the thread's console wave in the group: its first thread over the wave size)
                let e = self.s.entry;
                let thread = self.console_thread();
                let shift = self.s.m.i32(wave.trailing_zeros());
                let w = self.s.m.bin(e, Bin::LShr, thread, shift);
                let per = self.s.m.i32(rows * wave);
                let at = self.s.m.bin(e, Bin::Mul, w, per);
                let base = self.s.m.i32(base);
                let r = self.s.m.bin(e, Bin::Add, at, base);
                self.mirror.as_mut().expect("a lane array").row = Some(r);
                r
            }
        };
        let c = self.cur;
        let mask = self.s.m.i32(wave - 1);
        let lane = self.s.m.bin(c, Bin::And, lane, mask);
        let k = self.s.m.i32(k as u32 * wave);
        let at = self.s.m.bin(c, Bin::Add, row, k);
        let at = self.s.m.bin(c, Bin::Add, at, lane);
        let lds = self.s.lds();
        self.s.m.element(c, lds, at)
    }

    /// The row of VGPR `reg` when it is a lane array kept in LDS.
    pub(super) fn mirrored(&self, reg: u8) -> Option<usize> {
        self.mirror.as_ref()?.regs.iter().position(|&r| r == reg)
    }

    /// The lane arrays' values on entry (the hardware's, or zero), each lane its own: in the
    /// entry block, where every lane runs.
    pub(super) fn mirror_entry(&mut self) {
        let Some(regs) = self.mirror.as_ref().map(|m| m.regs.clone()) else { return };
        for (k, r) in regs.into_iter().enumerate() {
            let input = self.x.p.inputs.iter().find(|i| i.0 == Reg::V(r)).map(|i| i.1);
            let x = match input.map(|v| self.i32_of(v)) {
                Some(Ok(x)) => x,
                _ => self.s.m.i32(0),
            };
            let lane = self.lane_index();
            let ptr = self.mirror_ptr(k, lane);
            self.s.m.store(self.cur, ptr, x);
        }
    }

    /// After instruction `i` of block `b`: each lane array it wrote, the lane's new value stored
    /// (a lane EXEC left out within the block stores the value it kept).
    pub(super) fn mirror_writes(&mut self, b: usize, i: usize) {
        if self.mirror.is_none() {
            return;
        }
        let inst = &self.x.p.blocks[b].insts[i];
        for &(reg, w) in &inst.writes {
            let Reg::V(r) = reg else { continue };
            let Some(k) = self.mirrored(r) else { continue };
            match self.i32_of(w) {
                Ok(x) => {
                    let lane = self.lane_index();
                    let ptr = self.mirror_ptr(k, lane);
                    self.s.m.store(self.cur, ptr, x);
                }
                Err(why) => {
                    self.mirror.as_mut().expect("a lane array").poison.insert(r, why);
                }
            }
        }
    }

    /// `v_writelane_b32` into lane array row `k`: lane `lane` takes `x` whether it runs or not
    /// (one running lane stores it).
    pub(super) fn mirror_lane_write(&mut self, k: usize, lane: V, x: V) {
        let i1 = self.s.t.i1;
        let first = self.s.op(self.cur, "waveIsFirstLane", Attr::NoUnwind, i1, 110, &[]);
        let at = self.begin_guarded(Some(first));
        let ptr = self.mirror_ptr(k, lane);
        self.s.m.store(self.cur, ptr, x);
        self.end_guarded(at, &[]);
    }

    /// `v_readlane_b32` of lane array `reg` (row `k`): lane `lane`'s dword, after a group-shared
    /// fence (this lane's stores before it, the wave's in their order).
    pub(super) fn mirror_lane_read(&mut self, reg: u8, k: usize, lane: V) -> Result<V, Why> {
        if let Some(&why) = self.mirror.as_ref().and_then(|m| m.poison.get(&reg)) {
            return Err(why);
        }
        let (mode, void) = (self.s.m.i32(8), self.s.t.void);
        self.s.op(self.cur, "barrier", Attr::NoDuplicate, void, 80, &[mode]);
        let ptr = self.mirror_ptr(k, lane);
        Ok(self.s.m.load(self.cur, ptr))
    }
}
