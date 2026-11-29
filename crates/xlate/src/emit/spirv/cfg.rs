//! The lowered program's blocks laid out as SPIR-V's structured control flow (SPIR-V 1.6
//! specification 2.11, "Structured Control Flow").
//!
//! DXIL takes any reducible graph of blocks; SPIR-V wants every conditional branch and every
//! loop to name where its paths meet again (a selection's merge block; a loop's merge block and
//! continue target), each such block named by one header only, a loop's back edges from its
//! continue target alone, and nothing branching into the middle of a construct. The lowering's
//! graph comes from the console program's structure (`crate::structure`), so it has those
//! points; this module finds them and adds the small blocks SPIR-V needs where the DXIL graph
//! shares one block between two roles. Nothing here changes what the program computes: blocks
//! are only added on edges (with joins forwarded through them) and blocks that only end the
//! program are copied per edge.
//!
//! How, per header, in reverse postorder (an enclosing header always comes first, so it takes a
//! shared block and the inner construct gets the added one):
//! - **Loops** (a block that back edges reach; the graph must be reducible, else the program
//!   fails by name). Every back edge goes through one new continue block, which forwards the
//!   header's joins. The loop's exits are the edges that leave its body (the blocks that reach
//!   the continue block without passing the header); an exit into blocks that only end the
//!   program (nothing after them reached from elsewhere) is a return inside the loop and needs
//!   no merge; the others must meet: their nearest common post-dominator is the merge block,
//!   or a new block on those edges when the meeting block has another role or is not dominated
//!   by the header. The header is split: the joins and the loop merge in the header, its code
//!   and branch in the block after it, so a back edge never enters code that splits later.
//! - **Selections** (any other block with two successors). A branch with one side to its
//!   innermost loop's merge or continue block is a break or continue and needs no merge. Else
//!   the merge is the block's immediate post-dominator within its innermost loop (the region's
//!   exit is that loop's continue block; paths that leave the loop or end the program count as
//!   ending nowhere), or within the whole function outside loops; a new block on the incoming
//!   edges when that block has another role; a new unreachable block when the paths never meet.
//!
//! Blocks that only end the program (no joins, at most a few instructions: the loop-limit stop,
//! the threads past a dispatch's count) are copied for each edge into them, so each copy sits
//! inside the construct its edge comes from.

use std::collections::{HashMap, HashSet};

use super::super::bitcode::V;

/// A join's incoming value: the program's own, or one of the joins this module adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum PVal {
    Orig(V),
    Synth(usize),
}

/// A join in a block of the plan.
#[derive(Debug, Clone)]
pub(crate) struct Phi {
    /// `Orig(i)`: the program's phi instruction `i`; `Synth(k)`: added, read as `PVal::Synth(k)`.
    pub key: PVal,
    /// The program's phi instruction whose type this join has.
    pub ty_inst: u32,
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
    dead: bool,
}

/// The program's blocks as SPIR-V lays them out.
pub(crate) struct Plan {
    pub nodes: Vec<Node>,
    /// The blocks in the order they are written: the entry first, each after its dominators.
    pub order: Vec<usize>,
}

/// What the structuriser is given: per program block, its successors (in its terminator's
/// order) and its joins ((phi instruction, incoming (value, block))), and whether a block that
/// ends the program may be copied per edge.
pub(crate) struct Input {
    pub succ: Vec<Vec<usize>>,
    pub phis: Vec<Vec<(u32, Vec<(V, usize)>)>>,
    pub copyable: Vec<bool>,
}

/// The analysis of the current graph.
struct Shape {
    preds: Vec<Vec<usize>>,
    /// Reverse postorder index (usize::MAX: unreachable).
    rpo_index: Vec<usize>,
    rpo: Vec<usize>,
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
                    .map(|(i, inc)| Phi {
                        key: PVal::Orig(V::Inst(*i)),
                        ty_inst: *i,
                        incoming: inc.iter().filter(|(_, p)| seen[*p]).map(|&(v, p)| (PVal::Orig(v), p)).collect(),
                    })
                    .collect(),
                merge: Merge::None,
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
            nodes.push(Node { content: Some(r), copy: true, succ: Vec::new(), phis: Vec::new(), merge: Merge::None, dead: false });
            nodes[u].succ[k] = c;
        }
        nodes[r].dead = true;
    }
    let mut w = Work { nodes, next_phi: 0, entry: 0, claimed: HashSet::new(), loops: HashMap::new(), done: HashSet::new() };
    // The entry block cannot be a loop header (SPIR-V's first block has no predecessors).
    if w.shape().preds[0].iter().any(|_| true) {
        let e = w.add(vec![0]);
        w.entry = e;
    }
    let mut rounds = 0usize;
    'work: loop {
        rounds += 1;
        if rounds > 4 * w.nodes.len() + 64 {
            return Err("a control-flow graph the structuriser does not settle".into());
        }
        let shape = w.shape();
        for &b in &shape.rpo {
            if w.done.contains(&b) {
                continue;
            }
            if shape.latches.contains_key(&b) {
                w.done.insert(b);
                w.lay_loop(b)?;
                continue 'work;
            }
            if w.nodes[b].succ.len() == 2 {
                w.done.insert(b);
                w.lay_selection(b, &shape)?;
                continue 'work;
            }
        }
        break;
    }
    let shape = w.shape();
    let mut order = shape.rpo.clone();
    // Added merge blocks no path reaches, after everything else.
    for (i, node) in w.nodes.iter().enumerate() {
        if !node.dead && shape.rpo_index[i] == NONE && node.content.is_none() && node.succ.is_empty() {
            order.push(i);
        }
    }
    Ok(Plan { nodes: w.nodes, order })
}

impl Work {
    /// A new block with no content branching to `succ` (one target) or ending nowhere (none).
    fn add(&mut self, succ: Vec<usize>) -> usize {
        self.nodes.push(Node { content: None, copy: false, succ, phis: Vec::new(), merge: Merge::None, dead: false });
        self.nodes.len() - 1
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
                let k = self.next_phi;
                self.next_phi += 1;
                self.nodes[n].phis.push(Phi { key: PVal::Synth(k), ty_inst: phi.ty_inst, incoming: moved });
                PVal::Synth(k)
            };
            phi.incoming = kept;
            phi.incoming.push((value, n));
        }
        self.nodes[m].phis = phis;
        n
    }

    /// Analyses the graph as it is now.
    fn shape(&self) -> Shape {
        let n = self.nodes.len();
        let mut preds = vec![Vec::new(); n];
        // Depth-first from the entry: postorder, and back edges (to a block on the stack).
        let mut rpo_index = vec![NONE; n];
        let mut post = Vec::new();
        let mut on_stack = vec![false; n];
        let mut seen = vec![false; n];
        let mut back = Vec::new();
        let mut stack = vec![(self.entry, 0usize)];
        seen[self.entry] = true;
        on_stack[self.entry] = true;
        while let Some(top) = stack.last_mut() {
            let (b, k) = *top;
            top.1 += 1;
            match self.nodes[b].succ.get(k) {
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
        }
        let idom = dominators(&rpo, &rpo_index, &preds, self.entry);
        let mut latches: HashMap<usize, Vec<usize>> = HashMap::new();
        for (u, h) in back {
            latches.entry(h).or_default().push(u);
        }
        Shape { preds, rpo_index, rpo, idom, latches }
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
        // The exits: targets outside the body of edges from it.
        let mut exits: Vec<usize> = Vec::new();
        for &b in &body {
            for &s in &self.nodes[b].succ {
                if !body.contains(&s) && !exits.contains(&s) {
                    exits.push(s);
                }
            }
        }
        // An exit into blocks that only end the program is a return inside the loop.
        let private = |t: usize, w: &Work, shape: &Shape| -> bool {
            if !shape.preds[t].iter().all(|p| body.contains(p)) {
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
            let (m0, between) = if meeting.len() == 1 {
                (meeting[0], HashSet::new())
            } else {
                let m0 = common_post_dominator(self, &shape, &meeting).ok_or("a loop whose exits never meet")?;
                // The blocks on the way from the exits to where they meet: part of the loop.
                let mut between = HashSet::new();
                let mut stack = meeting.clone();
                while let Some(x) = stack.pop() {
                    if x == m0 || !between.insert(x) {
                        continue;
                    }
                    if !dominates(&shape.idom, h, x) {
                        return Err("a loop whose exits meet only after code reached from outside the loop".into());
                    }
                    stack.extend(self.nodes[x].succ.iter().copied());
                }
                (m0, between)
            };
            let other_role = self.claimed.contains(&m0) || shape.latches.contains_key(&m0) || !dominates(&shape.idom, h, m0);
            if other_role {
                let from: Vec<usize> = shape.preds[m0].iter().copied().filter(|p| body.contains(p) || between.contains(p)).collect();
                self.redirect(&from, m0)
            } else {
                m0
            }
        };
        self.claimed.insert(merge);
        // The header split: joins and the loop merge here, its code and branch after.
        let h2 = self.add(Vec::new());
        self.nodes[h2].content = self.nodes[h].content.take();
        self.nodes[h2].copy = self.nodes[h].copy;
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

    fn lay_selection(&mut self, b: usize, shape: &Shape) -> Result<(), String> {
        // The innermost processed loop holding `b`.
        let mut inner: Option<(usize, HashSet<usize>, usize, usize)> = None;
        for (&h, &(m, c)) in &self.loops {
            let body = loop_body(shape, h, c);
            if body.contains(&b) && inner.as_ref().is_none_or(|i| body.len() < i.1.len()) {
                inner = Some((h, body, m, c));
            }
        }
        let succ = self.nodes[b].succ.clone();
        if let Some((_, _, m, c)) = &inner
            && succ.iter().any(|s| s == m || s == c)
        {
            return Ok(());
        }
        // The region: the loop's body with its continue block as the exit, or the function.
        let region: Option<&HashSet<usize>> = inner.as_ref().map(|i| &i.1);
        let exit = inner.as_ref().map(|i| i.3);
        let merge = match post_dominator(self, shape, region, exit, b) {
            None => self.add(Vec::new()),
            Some(m) => {
                let other_role = self.claimed.contains(&m)
                    || shape.latches.contains_key(&m)
                    || self.loops.values().any(|&(_, c)| c == m)
                    || !dominates(&shape.idom, b, m);
                if other_role {
                    let from: Vec<usize> = shape.preds[m].iter().copied().filter(|&p| dominates(&shape.idom, b, p)).collect();
                    if from.is_empty() {
                        return Err("a selection whose paths meet only at a block it does not reach".into());
                    }
                    self.redirect(&from, m)
                } else {
                    m
                }
            }
        };
        self.claimed.insert(merge);
        self.nodes[b].merge = Merge::Selection(merge);
        Ok(())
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
