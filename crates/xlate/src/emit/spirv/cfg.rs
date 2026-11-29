//! The lowered program's blocks laid out as SPIR-V's structured control flow (SPIR-V 1.6
//! specification 2.11, "Structured Control Flow").
//!
//! DXIL takes any reducible graph of blocks; SPIR-V wants every conditional branch and every
//! loop to name where its paths meet again (a selection's merge block; a loop's merge block and
//! continue target), each such block named by one header only, a loop's back edges from its
//! continue target alone, nothing branching into the middle of a construct, and nothing leaving
//! a construct other than to its merge block (or, from inside a loop, to that loop's merge block
//! or continue target: a break or a continue). A construct is the blocks its header dominates
//! and its merge block does not, dominance counted with each header's merge and continue blocks
//! as if branched to ("structural" dominance, as `spirv-val` counts it). Nothing here changes
//! what the program computes: blocks are only added on edges (with joins forwarded through
//! them), blocks that only end the program are copied per edge, and where edges to different
//! blocks must leave a construct through its one merge block they go there with a selector (a
//! join of constants, one per edge) that the merge block, and the blocks added after it, branch
//! on to send each path where it was going.
//!
//! How, in reverse postorder (an enclosing header always comes first, so it takes a shared block
//! and the inner construct gets the added one):
//! - **Loops** first, all of them (a block that back edges reach; the graph must be reducible,
//!   else the program fails by name). Every back edge goes through one new continue block, which
//!   forwards the header's joins. The loop's exits are the edges that leave its body (the blocks
//!   that reach the continue block without passing the header); an exit into blocks that only
//!   end the program (nothing after them reached from elsewhere) is a return inside the loop and
//!   needs no merge; the others must meet: their nearest common post-dominator is the merge
//!   block (the blocks between the exits and it in the loop's construct), or a new block on
//!   those edges when the meeting block has another role or is not dominated by the header.
//!   Where the exits do not meet so (no common post-dominator, or code between that is reached
//!   from outside the loop), every exit edge goes to one new merge block with a selector, which
//!   branches on to each exit's target after the loop. The header is split: the joins and the
//!   loop merge in the header, its code and branch in the block after it, so a back edge never
//!   enters code that splits later.
//! - **Selections** then (any other block with two successors). A branch with one side to its
//!   innermost loop's merge or continue block is a break or continue and needs no merge. Else
//!   the merge is the block's immediate post-dominator within its innermost loop's construct
//!   (the region's exit is that loop's continue block; paths that leave the loop or end the
//!   program count as ending nowhere), or within the whole function outside loops, when every
//!   edge out of the construct it gives goes there (a new block on those edges when that block
//!   has another role). Where some do not (a path that leaves for a block reached from outside
//!   the construct too: a jump past an enclosing construct's code, which the console's own
//!   branches give), the construct is the header and its arms (the blocks it dominates through
//!   the successors that have it as their only predecessor, as in Ramsey's "Beyond Relooper",
//!   2022: the joins it dominates come after it), and the edges leaving it go to its merge: the
//!   one block they all go to, or a new block on them; with a selector when they go to more than
//!   one, the blocks after it branching on to each (and those are laid out the same way, so a
//!   path leaving several constructs at once passes each one's merge in turn).
//! - **Values** last: where a block added on edges now joins paths before a block that reads a
//!   value, so that the value's definition no longer dominates the read, the value is joined
//!   (standard SSA construction: joins at its definition's iterated dominance frontier, undefined
//!   on the paths that do not pass the definition, which are never the ones the program takes to
//!   the read).
//!
//! Blocks that only end the program (no joins, at most a few instructions: the loop-limit stop,
//! the threads past a dispatch's count) are copied for each edge into them, so each copy sits
//! inside the construct its edge comes from.

use std::collections::{HashMap, HashSet};

use super::super::bitcode::V;

/// A join's incoming value: the program's own, one of the joins this module adds, no value (on
/// a path the program never takes with the value read), or a selector's constant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum PVal {
    Orig(V),
    Synth(usize),
    Undef,
    Const(u32),
}

/// A join's type: the program's instruction's, or a selector's (32-bit unsigned).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PTy {
    Of(u32),
    Selector,
}

/// A join in a block of the plan.
#[derive(Debug, Clone)]
pub(crate) struct Phi {
    /// `Orig(i)`: the program's phi instruction `i`; `Synth(k)`: added, read as `PVal::Synth(k)`.
    pub key: PVal,
    pub ty: PTy,
    /// (value, the plan block it comes from).
    pub incoming: Vec<(PVal, usize)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Merge {
    None,
    Selection(usize),
    /// Merge block, continue target.
    Loop(usize, usize),
}

/// A block of the plan.
#[derive(Debug, Clone)]
pub(crate) struct Node {
    /// The program's block whose instructions and branch condition this block carries (None:
    /// an added block, which only branches).
    pub content: Option<usize>,
    /// A copy of `content` (its values need ids of their own).
    pub copy: bool,
    /// Successors: as the content's terminator orders them (true, false), or the one branch.
    /// None and no content: an added merge block no path reaches (`OpUnreachable`).
    pub succ: Vec<usize>,
    pub phis: Vec<Phi>,
    pub merge: Merge,
    /// An added block's two-way branch: to `succ[0]` when the selector equals the constant.
    pub test: Option<(PVal, u32)>,
    dead: bool,
}

/// The program's blocks as SPIR-V lays them out.
pub(crate) struct Plan {
    pub nodes: Vec<Node>,
    /// The blocks in the order they are written: the entry first, each after its dominators.
    pub order: Vec<usize>,
    /// (plan block, value): what the block's instructions and branch read for the value instead
    /// (a join added because the value's definition no longer dominates the block).
    pub rename: HashMap<(usize, V), PVal>,
}

/// What the structuriser is given: per program block, its successors (in its terminator's
/// order) and its joins ((phi instruction, incoming (value, block))), whether a block that
/// ends the program may be copied per edge; per instruction, the block defining it and whether
/// its value can be joined; per block, the values from other blocks it reads.
pub(crate) struct Input {
    pub succ: Vec<Vec<usize>>,
    pub phis: Vec<Vec<(u32, Vec<(V, usize)>)>>,
    pub copyable: Vec<bool>,
    /// Per instruction: its block (usize::MAX: none).
    pub def_of: Vec<usize>,
    /// Per instruction: whether its value can be a join (a scalar).
    pub joinable: Vec<bool>,
    /// Per block: the instructions' values defined in other blocks that its instructions and
    /// branch read.
    pub uses: Vec<Vec<V>>,
}

/// The analysis of the current graph.
struct Shape {
    /// Predecessors by the branches.
    preds: Vec<Vec<usize>>,
    /// Predecessors with each header's merge (and continue) block counted as its successor.
    spreds: Vec<Vec<usize>>,
    /// Reverse postorder index (usize::MAX: unreachable).
    rpo_index: Vec<usize>,
    rpo: Vec<usize>,
    /// Immediate dominators (structural, or by the branches: [`Work::shape_of`]).
    idom: Vec<usize>,
    /// Loop header -> its back edges' sources.
    latches: HashMap<usize, Vec<usize>>,
}

const NONE: usize = usize::MAX;

struct Work {
    nodes: Vec<Node>,
    next_phi: usize,
    entry: usize,
    /// Blocks that already have a role: a merge block, a continue target.
    claimed: HashSet<usize>,
    /// Processed loops: header -> (merge, continue).
    loops: HashMap<usize, (usize, usize)>,
    done: HashSet<usize>,
}

pub(crate) fn plan(input: &Input) -> Result<Plan, String> {
    let n = input.succ.len();
    if n == 0 {
        return Err("a program with no blocks".into());
    }
    // The blocks reachable from the entry, each a node of its own.
    let mut seen = vec![false; n];
    let mut stack = vec![0];
    seen[0] = true;
    while let Some(b) = stack.pop() {
        for &s in &input.succ[b] {
            if !seen[s] {
                seen[s] = true;
                stack.push(s);
            }
        }
    }
    let mut nodes: Vec<Node> = (0..n)
        .map(|b| {
            let mut succ = input.succ[b].clone();
            if succ.len() == 2 && succ[0] == succ[1] {
                succ.pop();
            }
            Node {
                content: Some(b),
                copy: false,
                succ,
                phis: input.phis[b]
                    .iter()
                    .map(|(i, inc)| {
                        let mut incoming: Vec<(PVal, usize)> = Vec::new();
                        for &(v, p) in inc {
                            // One entry per predecessor (a branch with both sides here lists it twice).
                            if seen[p] && !incoming.iter().any(|&(_, q)| q == p) {
                                incoming.push((PVal::Orig(v), p));
                            }
                        }
                        Phi { key: PVal::Orig(V::Inst(*i)), ty: PTy::Of(*i), incoming }
                    })
                    .collect(),
                merge: Merge::None,
                test: None,
                dead: !seen[b],
            }
        })
        .collect();
    // Blocks that only end the program, copied per edge.
    let mut preds = vec![Vec::new(); n];
    for b in (0..n).filter(|&b| seen[b]) {
        for (k, &s) in nodes[b].succ.iter().enumerate() {
            preds[s].push((b, k));
        }
    }
    for r in 0..n {
        if !seen[r] || !input.copyable[r] || !nodes[r].succ.is_empty() || !nodes[r].phis.is_empty() || preds[r].len() < 2 || r == 0 {
            continue;
        }
        for &(u, k) in &preds[r] {
            let c = nodes.len();
            nodes.push(Node { content: Some(r), copy: true, succ: Vec::new(), phis: Vec::new(), merge: Merge::None, test: None, dead: false });
            nodes[u].succ[k] = c;
        }
        nodes[r].dead = true;
    }
    let mut w = Work { nodes, next_phi: 0, entry: 0, claimed: HashSet::new(), loops: HashMap::new(), done: HashSet::new() };
    // The entry block cannot be a loop header (SPIR-V's first block has no predecessors).
    if !w.shape().preds[0].is_empty() {
        let e = w.add(vec![0]);
        w.entry = e;
    }
    {
        let shape = w.shape();
        let mut heads: Vec<(&usize, &Vec<usize>)> = shape.latches.iter().collect();
        heads.sort();
        for (&h, us) in heads {
            if us.iter().any(|&u| !dominates(&shape.idom, h, u)) {
                return Err("an irreducible control-flow graph (a loop entered other than at its header)".into());
            }
        }
    }
    let limit = 8 * w.nodes.len() + 64;
    let mut rounds = 0usize;
    // The loops, outermost first.
    loop {
        rounds += 1;
        if rounds > limit {
            return Err("a control-flow graph the structuriser does not settle".into());
        }
        let shape = w.shape();
        let Some(h) = shape.rpo.iter().copied().find(|h| shape.latches.contains_key(h) && !w.loops.contains_key(h)) else {
            break;
        };
        w.lay_loop(h)?;
    }
    // The selections, outermost first.
    loop {
        rounds += 1;
        if rounds > limit + 16 * w.nodes.len() {
            return Err("a control-flow graph the structuriser does not settle".into());
        }
        let shape = w.shape();
        let Some(a) = shape.rpo.iter().copied().find(|a| w.nodes[*a].succ.len() == 2 && !w.done.contains(a)) else {
            break;
        };
        w.done.insert(a);
        w.lay_selection(a, &shape)?;
    }
    let rename = w.repair(input)?;
    // Written in reverse postorder of the branches; added merge blocks no path reaches after
    // everything else.
    let shape = w.shape_of(false);
    let mut order = shape.rpo.clone();
    for (i, node) in w.nodes.iter().enumerate() {
        if !node.dead && shape.rpo_index[i] == NONE && node.content.is_none() && node.succ.is_empty() {
            order.push(i);
        }
    }
    Ok(Plan { nodes: w.nodes, order, rename })
}

/// Where a value is read: by a block's instructions or branch, by its test, or as a join's
/// incoming value (block, join, entry).
#[derive(Debug, Clone, Copy)]
enum Read {
    At(usize, V),
    Test(usize),
    Incoming(usize, usize, usize),
}

impl Work {
    /// A new block with no content branching to `succ` (one target) or ending nowhere (none).
    fn add(&mut self, succ: Vec<usize>) -> usize {
        self.nodes.push(Node { content: None, copy: false, succ, phis: Vec::new(), merge: Merge::None, test: None, dead: false });
        self.nodes.len() - 1
    }

    /// A new added join's key.
    fn synth(&mut self) -> usize {
        self.next_phi += 1;
        self.next_phi - 1
    }

    /// The edges from `from` into `m` go to a new block that branches to `m`; `m`'s joins
    /// take those edges' values through it (a join of its own there when more than one).
    fn redirect(&mut self, from: &[usize], m: usize) -> usize {
        let n = self.add(vec![m]);
        for &u in from {
            for s in self.nodes[u].succ.iter_mut() {
                if *s == m {
                    *s = n;
                }
            }
        }
        let mut phis = std::mem::take(&mut self.nodes[m].phis);
        for phi in &mut phis {
            let (moved, kept): (Vec<(PVal, usize)>, Vec<(PVal, usize)>) = phi.incoming.iter().partition(|(_, p)| from.contains(p));
            if moved.is_empty() {
                continue;
            }
            let value = if moved.len() == 1 {
                moved[0].0
            } else {
                let k = self.synth();
                self.nodes[n].phis.push(Phi { key: PVal::Synth(k), ty: phi.ty, incoming: moved });
                PVal::Synth(k)
            };
            phi.incoming = kept;
            phi.incoming.push((value, n));
        }
        self.nodes[m].phis = phis;
        n
    }

    /// The edges `edges` ((from, to), to more than one block) go to one new block instead, with
    /// a selector: a join there of each edge's target's index (in the order the targets first
    /// appear in `edges`). It and the blocks added after it test the selector in turn and branch
    /// to each target; the targets' joins take the routed edges' values through it (undefined on
    /// the edges to other targets). An edge from a block whose other edge goes there too gets a
    /// block of its own first (a join takes one value per predecessor).
    fn funnel(&mut self, edges: &[(usize, usize)]) -> usize {
        let mut targets: Vec<usize> = Vec::new();
        for &(_, t) in edges {
            if !targets.contains(&t) {
                targets.push(t);
            }
        }
        let l = self.add(Vec::new());
        // (the funnel's predecessor, the edge's source, its target)
        let mut routed: Vec<(usize, usize, usize)> = Vec::new();
        for &(u, t) in edges {
            for k in 0..self.nodes[u].succ.len() {
                if self.nodes[u].succ[k] != t {
                    continue;
                }
                let p = if self.nodes[u].succ.contains(&l) {
                    let e = self.add(vec![l]);
                    self.nodes[u].succ[k] = e;
                    e
                } else {
                    self.nodes[u].succ[k] = l;
                    u
                };
                routed.push((p, u, t));
            }
        }
        let index = |t: usize| targets.iter().position(|&x| x == t).unwrap_or(0) as u32;
        let sel = self.synth();
        let incoming = routed.iter().map(|&(p, _, t)| (PVal::Const(index(t)), p)).collect();
        self.nodes[l].phis.push(Phi { key: PVal::Synth(sel), ty: PTy::Selector, incoming });
        // The targets' joins, forwarded: (target, join, the funnel's join).
        let mut forwarded: Vec<(usize, usize, usize)> = Vec::new();
        for &t in &targets {
            for j in 0..self.nodes[t].phis.len() {
                let mut incoming = Vec::new();
                for &(p, u, t2) in &routed {
                    let v = if t2 == t {
                        self.nodes[t].phis[j].incoming.iter().find(|&&(_, q)| q == u).map_or(PVal::Undef, |&(v, _)| v)
                    } else {
                        PVal::Undef
                    };
                    incoming.push((v, p));
                }
                let from: Vec<usize> = routed.iter().filter(|r| r.2 == t).map(|r| r.1).collect();
                self.nodes[t].phis[j].incoming.retain(|(_, q)| !from.contains(q));
                let k = self.synth();
                let ty = self.nodes[t].phis[j].ty;
                self.nodes[l].phis.push(Phi { key: PVal::Synth(k), ty, incoming });
                forwarded.push((t, j, k));
            }
        }
        // The tests: each block to its target when the selector is its index, else on.
        let mut from_of = vec![l; targets.len()];
        let mut cur = l;
        for (i, &t) in targets.iter().enumerate() {
            from_of[i] = cur;
            if i + 1 == targets.len() {
                self.nodes[cur].succ = vec![t];
            } else {
                let next = self.add(Vec::new());
                self.nodes[cur].test = Some((PVal::Synth(sel), i as u32));
                self.nodes[cur].succ = vec![t, next];
                cur = next;
            }
        }
        for (t, j, k) in forwarded {
            let from = from_of[index(t) as usize];
            self.nodes[t].phis[j].incoming.push((PVal::Synth(k), from));
        }
        l
    }

    /// `x`'s successors, with its merge and continue blocks when `structural`.
    fn ssucc(&self, x: usize, structural: bool) -> Vec<usize> {
        let mut s = self.nodes[x].succ.clone();
        if structural {
            match self.nodes[x].merge {
                Merge::None => {}
                Merge::Selection(m) => s.push(m),
                Merge::Loop(m, c) => s.extend([m, c]),
            }
        }
        s
    }

    /// Analyses the graph as it is now, dominance structural.
    fn shape(&self) -> Shape {
        self.shape_of(true)
    }

    /// Analyses the graph as it is now: reverse postorder and dominance by the branches and,
    /// when `structural`, each header's merge and continue blocks as its successors too.
    fn shape_of(&self, structural: bool) -> Shape {
        let n = self.nodes.len();
        let mut preds = vec![Vec::new(); n];
        let mut spreds = vec![Vec::new(); n];
        // Depth-first from the entry: postorder, and back edges (to a block on the stack).
        let mut rpo_index = vec![NONE; n];
        let mut post = Vec::new();
        let mut on_stack = vec![false; n];
        let mut seen = vec![false; n];
        let mut back = Vec::new();
        let succs: Vec<Vec<usize>> = (0..n).map(|x| self.ssucc(x, structural)).collect();
        let mut stack = vec![(self.entry, 0usize)];
        seen[self.entry] = true;
        on_stack[self.entry] = true;
        while let Some(top) = stack.last_mut() {
            let (b, k) = *top;
            top.1 += 1;
            match succs[b].get(k) {
                Some(&s) => {
                    if on_stack[s] {
                        back.push((b, s));
                    }
                    if !seen[s] {
                        seen[s] = true;
                        on_stack[s] = true;
                        stack.push((s, 0));
                    }
                }
                None => {
                    on_stack[b] = false;
                    post.push(b);
                    stack.pop();
                }
            }
        }
        let rpo: Vec<usize> = post.into_iter().rev().collect();
        for (i, &b) in rpo.iter().enumerate() {
            rpo_index[b] = i;
        }
        for &b in &rpo {
            for &s in &self.nodes[b].succ {
                preds[s].push(b);
            }
            for &s in &succs[b] {
                if !spreds[s].contains(&b) {
                    spreds[s].push(b);
                }
            }
        }
        let idom = dominators(&rpo, &rpo_index, &spreds, self.entry);
        let mut latches: HashMap<usize, Vec<usize>> = HashMap::new();
        for (u, h) in back {
            latches.entry(h).or_default().push(u);
        }
        Shape { preds, spreds, rpo_index, rpo, idom, latches }
    }

    fn lay_loop(&mut self, h: usize) -> Result<(), String> {
        let shape = self.shape();
        let latches = shape.latches[&h].clone();
        if latches.iter().any(|&u| !dominates(&shape.idom, h, u)) {
            return Err("an irreducible control-flow graph (a loop entered other than at its header)".into());
        }
        // Every back edge through one continue block.
        let c = self.redirect(&latches, h);
        self.claimed.insert(c);
        self.done.insert(c);
        let shape = self.shape();
        let body = loop_body(&shape, h, c);
        let mut body_sorted: Vec<usize> = body.iter().copied().collect();
        body_sorted.sort_by_key(|&b| shape.rpo_index[b]);
        // The exits: targets outside the body of edges from it.
        let mut exits: Vec<usize> = Vec::new();
        for &b in &body_sorted {
            for &s in &self.nodes[b].succ {
                if !body.contains(&s) && !exits.contains(&s) {
                    exits.push(s);
                }
            }
        }
        // An exit into blocks that only end the program is a return inside the loop.
        let private = |t: usize, w: &Work, shape: &Shape| -> bool {
            // (An enclosing loop's merge or continue block is a way out of that loop too.)
            if w.claimed.contains(&t) || !shape.preds[t].iter().all(|p| body.contains(p)) {
                return false;
            }
            let mut stack = vec![t];
            let mut seen = HashSet::from([t]);
            while let Some(x) = stack.pop() {
                if !dominates(&shape.idom, t, x) {
                    return false;
                }
                for &s in &w.nodes[x].succ {
                    if shape.latches.contains_key(&s) || w.claimed.contains(&s) {
                        return false;
                    }
                    if seen.insert(s) {
                        stack.push(s);
                    }
                }
            }
            true
        };
        let mut meeting: Vec<usize> = exits.iter().copied().filter(|&t| !private(t, self, &shape)).collect();
        // Every exit only ends the program: the loop's own way out (the first such exit not a
        // copied stop block, in reverse postorder) is its merge all the same; the others stay
        // returns inside it.
        if meeting.is_empty() {
            let mut own: Vec<usize> = exits.iter().copied().filter(|&t| !self.nodes[t].copy).collect();
            own.sort_by_key(|&t| shape.rpo_index[t]);
            meeting.extend(own.first());
        }
        let merge = if meeting.is_empty() {
            self.add(Vec::new())
        } else {
            // Exits the header does not dominate get a block of their own on the loop's edges.
            let mut changed = false;
            for t in meeting.iter_mut() {
                if !dominates(&shape.idom, h, *t) {
                    let from: Vec<usize> = shape.preds[*t].iter().copied().filter(|p| body.contains(p)).collect();
                    *t = self.redirect(&from, *t);
                    changed = true;
                }
            }
            let shape = if changed { self.shape() } else { shape };
            let body = loop_body(&shape, h, c);
            let met = if meeting.len() == 1 { Some((meeting[0], HashSet::new())) } else { self.meeting_point(&shape, h, &meeting) };
            match met {
                Some((m0, between)) => {
                    let other_role = self.claimed.contains(&m0) || shape.latches.contains_key(&m0) || !dominates(&shape.idom, h, m0);
                    if other_role {
                        let mut from: Vec<usize> = shape.preds[m0].iter().copied().filter(|p| body.contains(p) || between.contains(p)).collect();
                        from.sort_by_key(|&p| shape.rpo_index[p]);
                        self.redirect(&from, m0)
                    } else {
                        m0
                    }
                }
                // The exits go to one new merge block, which branches on to where each went.
                None => {
                    let mut body_sorted: Vec<usize> = body.iter().copied().collect();
                    body_sorted.sort_by_key(|&b| shape.rpo_index[b]);
                    let mut edges: Vec<(usize, usize)> = Vec::new();
                    for &b in &body_sorted {
                        for &s in &self.nodes[b].succ {
                            if meeting.contains(&s) && !edges.contains(&(b, s)) {
                                edges.push((b, s));
                            }
                        }
                    }
                    edges.sort_by_key(|&(u, t)| (shape.rpo_index[t], shape.rpo_index[u]));
                    self.funnel(&edges)
                }
            }
        };
        self.claimed.insert(merge);
        // The header split: joins and the loop merge here, its code and branch after.
        let h2 = self.add(Vec::new());
        self.nodes[h2].content = self.nodes[h].content.take();
        self.nodes[h2].copy = self.nodes[h].copy;
        self.nodes[h2].test = self.nodes[h].test.take();
        let succ = std::mem::replace(&mut self.nodes[h].succ, vec![h2]);
        for &s in &succ {
            for phi in &mut self.nodes[s].phis {
                for inc in &mut phi.incoming {
                    if inc.1 == h {
                        inc.1 = h2;
                    }
                }
            }
        }
        self.nodes[h2].succ = succ;
        self.nodes[h].merge = Merge::Loop(merge, c);
        self.loops.insert(h, (merge, c));
        Ok(())
    }

    /// Where a loop's exits `meeting` (more than one) meet: their nearest common
    /// post-dominator, and the blocks between them and it, which become part of the loop's
    /// construct; None when they do not meet, or meet only after code the header does not
    /// dominate or that has another role.
    fn meeting_point(&self, shape: &Shape, h: usize, meeting: &[usize]) -> Option<(usize, HashSet<usize>)> {
        let m0 = common_post_dominator(self, shape, meeting)?;
        let mut between = HashSet::new();
        let mut stack = meeting.to_vec();
        while let Some(x) = stack.pop() {
            if x == m0 || !between.insert(x) {
                continue;
            }
            if !dominates(&shape.idom, h, x) || self.claimed.contains(&x) || shape.latches.contains_key(&x) || x == h {
                return None;
            }
            stack.extend(self.nodes[x].succ.iter().copied());
        }
        Some((m0, between))
    }

    /// The innermost processed loop whose construct holds `b`: (header, merge, continue).
    fn innermost_loop(&self, shape: &Shape, b: usize) -> Option<(usize, usize, usize)> {
        let mut inner: Option<(usize, usize, usize)> = None;
        for (&h, &(m, c)) in &self.loops {
            if dominates(&shape.idom, h, b) && !dominates(&shape.idom, m, b) && inner.is_none_or(|(h0, ..)| shape.rpo_index[h] > shape.rpo_index[h0]) {
                inner = Some((h, m, c));
            }
        }
        inner
    }

    /// The edges leaving the construct of `a` whose merge would be `p` (None: the construct of
    /// its arms), other than to `sinks`: (from, to), in reverse postorder; and whether the
    /// construct holds a join `a` dominates directly (one whose paths only `a` can bring
    /// together, so it must be a merge of `a`'s: with `p`, not one).
    fn construct_exits(&self, shape: &Shape, a: usize, p: Option<usize>, sinks: &[usize]) -> (Vec<(usize, usize)>, bool) {
        let idom = &shape.idom;
        // A join `a` dominates directly comes after its arms (back edges not counted).
        let join = |x: usize| -> bool {
            let back = self.loops.get(&x).map(|&(_, c)| c);
            idom[x] == a && shape.spreds[x].iter().filter(|&&q| Some(q) != back).count() >= 2
        };
        let mut inside = HashSet::from([a]);
        let mut list = vec![a];
        let mut joins = false;
        let mut stack: Vec<usize> = self.nodes[a].succ.clone();
        while let Some(x) = stack.pop() {
            if inside.contains(&x) || sinks.contains(&x) || Some(x) == p || !dominates(idom, a, x) {
                continue;
            }
            if join(x) {
                joins = true;
                if p.is_none() {
                    continue;
                }
            }
            inside.insert(x);
            list.push(x);
            stack.extend(self.nodes[x].succ.iter().copied());
        }
        list.sort_by_key(|&x| shape.rpo_index[x]);
        let mut exits: Vec<(usize, usize)> = Vec::new();
        for &u in &list {
            for &t in &self.nodes[u].succ {
                if !inside.contains(&t) && !sinks.contains(&t) && !exits.contains(&(u, t)) {
                    exits.push((u, t));
                }
            }
        }
        exits.sort_by_key(|&(u, t)| (shape.rpo_index[t], shape.rpo_index[u]));
        (exits, joins)
    }

    fn lay_selection(&mut self, a: usize, shape: &Shape) -> Result<(), String> {
        let inner = self.innermost_loop(shape, a);
        let sinks: Vec<usize> = inner.map(|(_, m, c)| vec![m, c]).unwrap_or_default();
        let succ = self.nodes[a].succ.clone();
        // A break or a continue.
        if succ.iter().any(|s| sinks.contains(s)) {
            return Ok(());
        }
        let other_role = |w: &Work, m: usize| w.claimed.contains(&m) || shape.latches.contains_key(&m) || w.loops.values().any(|&(_, c)| c == m);
        // The immediate post-dominator within the region (the innermost loop's construct, its
        // exit the continue block; or the function), when every edge out of the construct it
        // gives goes there.
        let region: Option<HashSet<usize>> = inner.map(|(h, m, _)| {
            shape.rpo.iter().copied().filter(|&x| dominates(&shape.idom, h, x) && !dominates(&shape.idom, m, x)).collect()
        });
        let exit = inner.map(|i| i.2);
        if let Some(p) = post_dominator(self, shape, region.as_ref(), exit, a)
            && dominates(&shape.idom, a, p)
        {
            let (exits, joins) = self.construct_exits(shape, a, Some(p), &sinks);
            if exits.iter().all(|&(_, t)| t == p) && !joins {
                if self.loops.values().any(|&(m, _)| m == p) {
                    return Err("a selection whose merge would be a loop's merge block".into());
                }
                let merge = if other_role(self, p) {
                    // (`p` may be the loop's continue block, whose edges are not exits.)
                    let back = shape.latches.get(&p).cloned().unwrap_or_default();
                    let mut from: Vec<usize> = shape.preds[p].iter().copied().filter(|&q| dominates(&shape.idom, a, q) && !back.contains(&q)).collect();
                    from.sort_by_key(|&q| shape.rpo_index[q]);
                    from.dedup();
                    self.redirect(&from, p)
                } else {
                    p
                };
                self.claimed.insert(merge);
                self.nodes[a].merge = Merge::Selection(merge);
                return Ok(());
            }
        }
        // The construct of its arms; the edges leaving it go to its merge.
        let (exits, _) = self.construct_exits(shape, a, None, &sinks);
        let mut targets: Vec<usize> = Vec::new();
        for &(_, t) in &exits {
            if !targets.contains(&t) {
                targets.push(t);
            }
        }
        let merge = match targets[..] {
            [] => self.add(Vec::new()),
            [t] => {
                if shape.idom[t] == a && !other_role(self, t) {
                    t
                } else {
                    let mut from: Vec<usize> = Vec::new();
                    for &(u, _) in &exits {
                        if !from.contains(&u) {
                            from.push(u);
                        }
                    }
                    self.redirect(&from, t)
                }
            }
            _ => self.funnel(&exits),
        };
        self.claimed.insert(merge);
        self.nodes[a].merge = Merge::Selection(merge);
        Ok(())
    }

    /// The values whose definitions no longer dominate where they are read, joined where their
    /// paths meet: (block, value) to what the block reads instead; joins' incoming values and
    /// tests rewritten in place.
    fn repair(&mut self, input: &Input) -> Result<HashMap<(usize, V), PVal>, String> {
        let shape = self.shape_of(false);
        let n = self.nodes.len();
        let reached = |x: usize| shape.rpo_index[x] != NONE;
        // Where each value is defined.
        let mut at_phi: HashMap<PVal, usize> = HashMap::new();
        let mut content_node = vec![NONE; input.succ.len()];
        for k in 0..n {
            if !reached(k) || self.nodes[k].dead {
                continue;
            }
            if let Some(b) = self.nodes[k].content
                && !self.nodes[k].copy
            {
                content_node[b] = k;
            }
            for phi in &self.nodes[k].phis {
                at_phi.insert(phi.key, k);
            }
        }
        let def = |v: PVal| -> usize {
            if let Some(&k) = at_phi.get(&v) {
                return k;
            }
            match v {
                PVal::Orig(V::Inst(i)) => input.def_of.get(i as usize).and_then(|&b| content_node.get(b).copied()).unwrap_or(NONE),
                _ => NONE,
            }
        };
        let block_of = |v: V| match v {
            V::Inst(i) => input.def_of.get(i as usize).copied().unwrap_or(NONE),
            _ => NONE,
        };
        // The reads not dominated by their definitions, by value in the order first found.
        let mut broken: Vec<(PVal, Vec<Read>)> = Vec::new();
        let note = |v: PVal, r: Read, broken: &mut Vec<(PVal, Vec<Read>)>| match broken.iter_mut().find(|(x, _)| *x == v) {
            Some((_, rs)) => rs.push(r),
            None => broken.push((v, vec![r])),
        };
        for &u in &shape.rpo {
            let node = &self.nodes[u];
            if let Some(b) = node.content {
                for &v in input.uses.get(b).map(Vec::as_slice).unwrap_or(&[]) {
                    if block_of(v) == b {
                        continue;
                    }
                    let d = def(PVal::Orig(v));
                    if d != NONE && !dominates(&shape.idom, d, u) {
                        note(PVal::Orig(v), Read::At(u, v), &mut broken);
                    }
                }
            }
            if let Some((s, _)) = node.test {
                let d = def(s);
                if d != NONE && !dominates(&shape.idom, d, u) {
                    note(s, Read::Test(u), &mut broken);
                }
            }
            for (pi, phi) in node.phis.iter().enumerate() {
                for (ii, &(v, p)) in phi.incoming.iter().enumerate() {
                    if !matches!(v, PVal::Orig(V::Inst(_)) | PVal::Synth(_)) || !reached(p) {
                        continue;
                    }
                    let d = def(v);
                    if d != NONE && !dominates(&shape.idom, d, p) {
                        note(v, Read::Incoming(u, pi, ii), &mut broken);
                    }
                }
            }
        }
        if broken.is_empty() {
            return Ok(HashMap::new());
        }
        // Dominance frontiers (Cooper, Harvey and Kennedy).
        let mut frontier: Vec<Vec<usize>> = vec![Vec::new(); n];
        for &b in &shape.rpo {
            if shape.preds[b].len() < 2 {
                continue;
            }
            for &p in &shape.preds[b] {
                let mut r = p;
                while r != shape.idom[b] && r != NONE {
                    if !frontier[r].contains(&b) {
                        frontier[r].push(b);
                    }
                    if shape.idom[r] == r {
                        break;
                    }
                    r = shape.idom[r];
                }
            }
        }
        let mut rename: HashMap<(usize, V), PVal> = HashMap::new();
        for (v, reads) in broken {
            let ty = match v {
                PVal::Orig(V::Inst(i)) => {
                    if !input.joinable.get(i as usize).copied().unwrap_or(false) {
                        return Err("a value that cannot be joined (a structure, pointer or resource) read where its definition no longer reaches, after restructuring".into());
                    }
                    PTy::Of(i)
                }
                PVal::Synth(_) => {
                    let k = at_phi[&v];
                    self.nodes[k].phis.iter().find(|p| p.key == v).map(|p| p.ty).ok_or("an added join not found")?
                }
                _ => return Err("an unexpected value read where its definition does not reach".into()),
            };
            let d = def(v);
            // The joins: the definition's iterated dominance frontier (but itself).
            let mut joins: Vec<usize> = Vec::new();
            let mut work = vec![d];
            while let Some(x) = work.pop() {
                for &y in &frontier[x] {
                    if y != d && !joins.contains(&y) {
                        joins.push(y);
                        work.push(y);
                    }
                }
            }
            joins.sort_by_key(|&x| shape.rpo_index[x]);
            let keys: Vec<usize> = joins.iter().map(|_| self.synth()).collect();
            let reaching = |x: usize| -> PVal {
                let mut x = x;
                loop {
                    if let Some(i) = joins.iter().position(|&j| j == x) {
                        return PVal::Synth(keys[i]);
                    }
                    if x == d {
                        return v;
                    }
                    if shape.idom[x] == x || shape.idom[x] == NONE {
                        return PVal::Undef;
                    }
                    x = shape.idom[x];
                }
            };
            for r in reads {
                match r {
                    Read::At(u, ov) => {
                        rename.insert((u, ov), reaching(u));
                    }
                    Read::Test(u) => {
                        let val = reaching(u);
                        if let Some(t) = self.nodes[u].test.as_mut() {
                            t.0 = val;
                        }
                    }
                    Read::Incoming(u, pi, ii) => {
                        let p = self.nodes[u].phis[pi].incoming[ii].1;
                        self.nodes[u].phis[pi].incoming[ii].0 = reaching(p);
                    }
                }
            }
            for (i, &j) in joins.iter().enumerate() {
                let incoming = shape.preds[j].iter().map(|&q| (reaching(q), q)).collect();
                self.nodes[j].phis.push(Phi { key: PVal::Synth(keys[i]), ty, incoming });
            }
        }
        Ok(rename)
    }
}

/// Whether `a` dominates `b` (`idom` from [`dominators`]).
fn dominates(idom: &[usize], a: usize, b: usize) -> bool {
    let mut x = b;
    loop {
        if x == a {
            return true;
        }
        if x == NONE || idom[x] == x || idom[x] == NONE {
            return false;
        }
        x = idom[x];
    }
}

/// Immediate dominators (Cooper, Harvey and Kennedy, "A Simple, Fast Dominance Algorithm"):
/// `idom[entry] == entry`, NONE for blocks not reached.
fn dominators(rpo: &[usize], rpo_index: &[usize], preds: &[Vec<usize>], entry: usize) -> Vec<usize> {
    let mut idom = vec![NONE; rpo_index.len()];
    idom[entry] = entry;
    let intersect = |idom: &[usize], mut a: usize, mut b: usize| {
        while a != b {
            while rpo_index[a] > rpo_index[b] {
                a = idom[a];
            }
            while rpo_index[b] > rpo_index[a] {
                b = idom[b];
            }
        }
        a
    };
    let mut changed = true;
    while changed {
        changed = false;
        for &b in rpo.iter().skip(1) {
            let mut new = NONE;
            for &p in &preds[b] {
                if idom[p] == NONE {
                    continue;
                }
                new = if new == NONE { p } else { intersect(&idom, p, new) };
            }
            if new != NONE && idom[b] != new {
                idom[b] = new;
                changed = true;
            }
        }
    }
    idom
}

/// A loop's body: its header and the blocks that reach its continue block `c` without passing
/// the header.
fn loop_body(shape: &Shape, h: usize, c: usize) -> HashSet<usize> {
    let mut body = HashSet::from([h, c]);
    let mut stack = vec![c];
    while let Some(x) = stack.pop() {
        for &p in &shape.preds[x] {
            if body.insert(p) {
                stack.push(p);
            }
        }
    }
    body
}

/// The forward successors of `x` for post-dominance: a processed loop's continue block goes on
/// to its merge (the loop taken as one step), not back to its header.
fn forward(w: &Work, x: usize) -> Vec<usize> {
    for &(m, c) in w.loops.values() {
        if c == x {
            return vec![m];
        }
    }
    w.nodes[x].succ.clone()
}

/// Immediate post-dominator of `b` within `region` (all reached blocks when None), whose exit
/// is `exit` (a virtual exit after every block with no successor when None): paths that leave
/// the region or never reach the exit do not count. None when `b` reaches no exit or only the
/// virtual one post-dominates it.
fn post_dominator(w: &Work, shape: &Shape, region: Option<&HashSet<usize>>, exit: Option<usize>, b: usize) -> Option<usize> {
    let n = w.nodes.len();
    let virt = n;
    let inside = |x: usize| shape.rpo_index[x] != NONE && region.is_none_or(|r| r.contains(&x));
    // Successors in the region; the exit has none but the virtual exit.
    let succ = |x: usize| -> Vec<usize> {
        if Some(x) == exit {
            return vec![virt];
        }
        let s: Vec<usize> = forward(w, x).into_iter().filter(|&s| inside(s)).collect();
        if s.is_empty() && exit.is_none() && forward(w, x).is_empty() {
            vec![virt]
        } else {
            s
        }
    };
    // The blocks that reach the virtual exit, by a reverse walk from it.
    let mut rpreds: HashMap<usize, Vec<usize>> = HashMap::new();
    let nodes: Vec<usize> = (0..n).filter(|&x| inside(x)).collect();
    for &x in &nodes {
        for s in succ(x) {
            rpreds.entry(s).or_default().push(x);
        }
    }
    let mut reach = HashSet::from([virt]);
    let mut stack = vec![virt];
    while let Some(x) = stack.pop() {
        for &p in rpreds.get(&x).map(Vec::as_slice).unwrap_or(&[]) {
            if reach.insert(p) {
                stack.push(p);
            }
        }
    }
    if !reach.contains(&b) {
        return None;
    }
    // Dominators of the reversed graph from the virtual exit.
    let mut order = Vec::new();
    let mut seen = HashSet::from([virt]);
    let mut st = vec![(virt, 0usize)];
    while let Some(top) = st.last_mut() {
        let (x, k) = *top;
        top.1 += 1;
        let ps = rpreds.get(&x).cloned().unwrap_or_default();
        match ps.get(k) {
            Some(&p) => {
                if seen.insert(p) {
                    st.push((p, 0));
                }
            }
            None => {
                order.push(x);
                st.pop();
            }
        }
    }
    order.reverse();
    let mut index = vec![NONE; n + 1];
    for (i, &x) in order.iter().enumerate() {
        index[x] = i;
    }
    let mut preds = vec![Vec::new(); n + 1];
    for &x in &order {
        if x == virt {
            continue;
        }
        for s in succ(x) {
            if index[s] != NONE {
                preds[x].push(s);
            }
        }
    }
    let ipdom = dominators(&order, &index, &preds, virt);
    let p = ipdom[b];
    (p != virt && p != NONE).then_some(p)
}

/// The nearest block every path from each of `blocks` passes before the program ends (back
/// edges not followed), or None.
fn common_post_dominator(w: &Work, shape: &Shape, blocks: &[usize]) -> Option<usize> {
    // The post-dominator chains of each, the first block common to all.
    let chain = |b: usize| -> Vec<usize> {
        let mut c = vec![b];
        let mut x = b;
        while let Some(p) = post_dominator(w, shape, None, None, x) {
            c.push(p);
            x = p;
        }
        c
    };
    let chains: Vec<Vec<usize>> = blocks.iter().map(|&b| chain(b)).collect();
    chains[0].iter().copied().find(|x| chains[1..].iter().all(|c| c.contains(x)))
}
