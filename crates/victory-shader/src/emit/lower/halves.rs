//! Wave64 on a 32-lane host ([`Options::wave32_host`](crate::emit::Options)):
//! Apple's Metal Shader Converter takes `WaveSize(32)` only, and Apple GPUs
//! run 32-lane SIMD groups.
//!
//! One thread stays one console lane. A console wave of 64 lanes is two host
//! waves of the group (flat ids `64n..64n+31` and `64n+32..64n+63`), and a
//! thread's console lane is its group index modulo 64 (`console_flat`, which
//! also makes the host lane the console's). What stays inside 32 lanes is
//! the host's own: DPP rows and quads, `ds_swizzle` (its masks keep bit 5),
//! `ds_bpermute_b32`, `v_mbcnt`, `v_writelane`, lane-bit tests of masks held as numbers and
//! `v_readfirstlane` (read per half: the console reads the first lane EXEC
//! leaves on, and the translation has always read the first lane that runs,
//! so a value that is not the same in both halves is where it differs).
//!
//! What reaches across the two halves goes through group-shared memory (the
//! `xchg` array, one dword per thread) between two group barriers: a ballot
//! of a mask read as data, `v_readlane_b32`, `ds_append` / `ds_consume` and the
//! reductions and prefixes of whole-wave sections. A ballot is each
//! half's 32 bits, joined; a lane read is a load at the source lane's slot;
//! a reduction is each half's result, combined; a prefix combines the lower
//! half's total with each upper lane's prefix. Lanes the group lacks (a group
//! whose lanes are not a multiple of 64) write no slot: their ballot bits are
//! 0, a missing upper half adds nothing to a reduction, and a lane read of
//! one gives 0.
//!
//! Group barriers need every thread of the group. Such an operation is
//! therefore lowered only in a block each thread runs exactly once
//! ([`once_blocks`](super::once_blocks)), or, in a group that is one console
//! wave, in one reached by uniform (SCC) branches alone and outside any loop
//! ([`wave_blocks`](super::wave_blocks)): both halves then arrive together.
//! A block outside any loop that holds one of the title's own `s_barrier`s
//! counts too ([`barrier_blocks`](super::barrier_blocks)): the console's
//! barrier waits for every wave that has not ended, so the title brings every
//! live wave there together, and the host's group barrier for it already
//! relies on that (not past a branch on an SCC from a `v_readfirstlane`,
//! unless of an LDS word read alike in a barrier phase: `barrier_reads`).
//! An SCC computed from a `v_readfirstlane` is not uniform here: each half
//! reads its own first lane. Elsewhere (in a branch of EXEC, a
//! per-lane loop) the translation is refused. Cost: two barriers and a
//! shared-memory round trip per such operation, 4 bytes per thread of
//! group-shared memory in all, and `WaveSize(32)` in place of 64.
//!
//! LDS that lanes of one console wave share without a barrier (the console
//! runs the wave in lockstep) gets the group barriers `narrow_waves` adds
//! ([`split_wave_barriers`](super::split_wave_barriers)), or is refused.

use super::{Lower, Why};
use crate::emit::bitcode::{Attr, Bin, Rmw, Term, V, pred};
use crate::emit::shader::flags;
use crate::emit::wave::Op;

impl Lower<'_> {
    /// A group barrier with a shared-memory fence in DXIL block `at`, or with `pair_sync` the
    /// barrier of this console wave's two host waves ([`Self::pair_barrier`]). Returns the DXIL
    /// block the code goes on in.
    fn xchg_barrier(&mut self, at: usize) -> Result<usize, Why> {
        if self.pair_sync {
            return self.pair_barrier(at);
        }
        let mode = self.s.m.i32(1 | 8);
        let void = self.s.t.void;
        self.s
            .op(at, "barrier", Attr::NoDuplicate, void, 80, &[mode]);
        Ok(at)
    }

    /// The pair counters start at 0: every thread writes its console wave's, then one group
    /// barrier (in the entry block, which every thread runs once).
    pub(super) fn clear_pairs(&mut self) {
        let e = self.s.entry;
        let f = self.console_flat();
        let six = self.s.m.i32(6);
        let w = self.s.m.bin(e, Bin::LShr, f, six);
        let g = self.s.pairs();
        let slot = self.s.m.element(e, g, w);
        let z = self.s.m.i32(0);
        self.s.m.store(e, slot, z);
        let mode = self.s.m.i32(1 | 8);
        let void = self.s.t.void;
        self.s.op(e, "barrier", Attr::NoDuplicate, void, 80, &[mode]);
    }

    /// A barrier of the two host waves of this thread's console wave alone, in lockstep of several
    /// console waves a group (`pair_sync`): Metal has no barrier scoped to two SIMD groups, and a
    /// group barrier would wait for console waves that took another way.
    ///
    /// Each console wave has a counter in group-shared memory (`pairs`), 0 at entry. Every thread
    /// of the wave adds 1 and waits until the counter reaches the next multiple of the wave's
    /// thread count `n`: the `k`th barrier's adds give `[k n, (k + 1) n)`, and no thread adds for
    /// barrier `k + 1` before all `n` have added for `k` (it waits for them first). Lockstep keeps
    /// every thread of a console wave on one program counter, so both host waves reach each such
    /// barrier, in the same order. Shared-memory fences on either side order the exchange's
    /// stores and loads.
    ///
    /// Guess: SIMD groups of one threadgroup make progress while another spins (Apple GPUs run
    /// them as separate threads of one core). The wait is bounded (2^20 polls) so a host that does
    /// not would give wrong values, not hang the GPU. Must be emitted in the current block (it
    /// splits it).
    pub(super) fn pair_barrier(&mut self, at: usize) -> Result<usize, Why> {
        if at != self.cur {
            return Err("an exchange between host waves in an earlier block, in lockstep of \
                        several console waves a group");
        }
        let i32t = self.s.t.i32;
        let void = self.s.t.void;
        let fence = self.s.m.i32(8);
        self.s.op(at, "barrier", Attr::NoDuplicate, void, 80, &[fence]);
        let f = self.console_flat();
        let (six, one, z) = (self.s.m.i32(6), self.s.m.i32(1), self.s.m.i32(0));
        let w = self.s.m.bin(at, Bin::LShr, f, six);
        let g = self.s.pairs();
        let slot = self.s.m.element(at, g, w);
        let old = self.s.m.atomic(at, Rmw::Add, slot, one);
        // The wave's threads: 64, or what the group's last console wave has.
        let lanes: u32 = self.s.threads.map_or(64, |t| t.iter().product());
        let k64 = self.s.m.i32(64);
        let n = if lanes.is_multiple_of(64) {
            k64
        } else {
            let last = self.s.m.i32(lanes / 64);
            let rest = self.s.m.i32(lanes % 64);
            let is_last = self.s.m.cmp(at, pred::EQ, w, last);
            self.s.m.select(at, is_last, rest, k64)
        };
        let q = self.s.m.bin(at, Bin::UDiv, old, n);
        let q = self.s.m.bin(at, Bin::Add, q, one);
        let target = self.s.m.bin(at, Bin::Mul, q, n);
        let (spin, done) = (self.s.m.new_block(), self.s.m.new_block());
        self.s.m.terminate(at, Term::Br(spin));
        let tries = self.s.m.phi(spin, i32t);
        let now = self.s.m.atomic(spin, Rmw::Or, slot, z);
        let gap = self.s.m.bin(spin, Bin::Sub, now, target);
        let there = self.s.m.cmp(spin, pred::SGE, gap, z);
        let more = self.s.m.bin(spin, Bin::Add, tries, one);
        self.s.m.set_phi(tries, vec![(z, at), (more, spin)]);
        let limit = self.s.m.i32(1 << 20);
        let out = self.s.m.cmp(spin, pred::IUGE, more, limit);
        let leave = self.s.m.bin(spin, Bin::Or, there, out);
        self.s.m.terminate(spin, Term::CondBr(leave, done, spin));
        self.s.op(done, "barrier", Attr::NoDuplicate, void, 80, &[fence]);
        self.cur = done;
        Ok(done)
    }

    /// Whether every thread of the group (both halves of a console wave)
    /// reaches IR block `ir` together.
    fn exchange_site(&self, ir: usize) -> Result<(), Why> {
        // In lockstep every thread reaches every block together (`lockstep.rs`).
        if self.once[ir] || self.x.st.lockstep {
            return Ok(());
        }
        Err(super::DIVERGENT_EXCHANGE)
    }

    /// The group-shared slot `index`.
    fn xchg_slot(&mut self, at: usize, index: V) -> V {
        let g = self.s.xchg();
        self.s.m.element(at, g, index)
    }

    /// Whether exchange slot `index`, which holds lanes `index << shift` on, is a thread's, where
    /// the group's lanes are not a multiple of 64 (its last console wave lacks lanes, or a whole
    /// host wave, and no thread writes their slots). `None`: every slot is a thread's.
    fn xchg_written(&mut self, at: usize, index: V, shift: u32) -> Option<V> {
        let lanes: u32 = self.s.threads.map_or(0, |t| t.iter().product());
        if lanes.is_multiple_of(64) {
            return None;
        }
        let k = self.s.m.i32(shift);
        let first = self.s.m.bin(at, Bin::Shl, index, k);
        let n = self.s.m.i32(lanes);
        Some(self.s.m.cmp(at, pred::IULT, first, n))
    }

    /// The low and high words of the current host wave's active ballot.
    pub(super) fn host_ballot(&mut self, at: usize, on: V) -> (V, V) {
        let i32t = self.s.t.i32;
        let four = self.s.m.named_struct("dx.types.fouri32", vec![i32t; 4]);
        let ballot = self
            .s
            .op(at, "waveActiveBallot", Attr::NoUnwind, four, 116, &[on]);
        self.s.flags |= flags::WAVE_OPS;
        (
            self.s.m.extract(at, ballot, 0),
            self.s.m.extract(at, ballot, 1),
        )
    }

    /// The console's ballot of `on` in DXIL block `at` (IR block `ir`): the
    /// low and high dwords.
    pub(super) fn wide_ballot(&mut self, at: usize, ir: usize, on: V) -> Result<(V, V), Why> {
        let (x, y) = self.host_ballot(at, on);
        if !self.halves {
            return Ok((x, y));
        }
        self.exchange_site(ir)?;
        let f = self.console_flat();
        let (five, six, one) = (self.s.m.i32(5), self.s.m.i32(6), self.s.m.i32(1));
        let mine = self.s.m.bin(at, Bin::LShr, f, five);
        let slot = self.xchg_slot(at, mine);
        self.s.m.store(at, slot, x);
        let at = self.xchg_barrier(at)?;
        let pair = self.s.m.bin(at, Bin::LShr, f, six);
        let lo_at = self.s.m.bin(at, Bin::Shl, pair, one);
        let hi_at = self.s.m.bin(at, Bin::Add, lo_at, one);
        let (lo_p, hi_p) = (self.xchg_slot(at, lo_at), self.xchg_slot(at, hi_at));
        let (lo, hi) = (self.s.m.load(at, lo_p), self.s.m.load(at, hi_p));
        let at = self.xchg_barrier(at)?;
        // A missing upper half has no lanes on.
        let hi = match self.xchg_written(at, hi_at, 5) {
            Some(there) => {
                let z = self.s.m.i32(0);
                self.s.m.select(at, there, hi, z)
            }
            None => hi,
        };
        Ok((lo, hi))
    }

    /// `x` of console lane `lane` (the low six bits count).
    pub(super) fn wide_read_lane(&mut self, x: V, lane: V) -> Result<V, Why> {
        if !self.host32 {
            return Ok(self.read_lane(x, lane));
        }
        let c = self.cur;
        let (k31, k32, z) = (self.s.m.i32(31), self.s.m.i32(32), self.s.m.i32(0));
        if !self.halves {
            // A group of 32 lanes or fewer: no thread holds a lane above 31.
            self.s.flags |= flags::WAVE_OPS;
            let low = self.s.m.bin(c, Bin::And, lane, k31);
            let r = self.read_lane(x, low);
            let there = self.s.m.cmp(c, pred::IULT, lane, k32);
            return Ok(self.s.m.select(c, there, r, z));
        }
        self.exchange_site(self.cur_ir)?;
        self.s.flags |= flags::WAVE_OPS;
        let f = self.console_flat();
        let slot = self.xchg_slot(c, f);
        self.s.m.store(c, slot, x);
        let c = self.xchg_barrier(c)?;
        let (k63, not63) = (self.s.m.i32(63), self.s.m.i32(!63));
        let wave = self.s.m.bin(c, Bin::And, f, not63);
        let lane = self.s.m.bin(c, Bin::And, lane, k63);
        let src = self.s.m.bin(c, Bin::Or, wave, lane);
        let p = self.xchg_slot(c, src);
        let r = self.s.m.load(c, p);
        let c = self.xchg_barrier(c)?;
        // Guess: a lane the group lacks reads as 0 (the console reads whatever its VGPR holds).
        Ok(match self.xchg_written(c, src, 0) {
            Some(there) => self.s.m.select(c, there, r, z),
            None => r,
        })
    }

    /// The console lane `v_readfirstlane_b32` reads in lockstep (`lockstep.rs`): the lowest bit of
    /// EXEC as `inst` reads it, as a number (0 when none is set).
    pub(super) fn lockstep_first_lane(&mut self, inst: &crate::ir::Inst) -> Result<V, Why> {
        use crate::ir::{EXEC, Reg};
        let c = self.cur;
        let word = |l: &mut Self, r: u8| -> Result<V, Why> {
            let v = inst.read(Reg::S(r)).ok_or("EXEC of a first lane read")?;
            let was = std::mem::replace(&mut l.mask_ok, true);
            let x = l.i32_of(v);
            l.mask_ok = was;
            x
        };
        let (lo, hi) = (word(self, EXEC)?, word(self, EXEC + 1)?);
        let i32t = self.s.t.i32;
        let flo = self.s.op(c, "unaryBits.i32", Attr::ReadNone, i32t, 32, &[lo]);
        let fhi = self.s.op(c, "unaryBits.i32", Attr::ReadNone, i32t, 32, &[hi]);
        let (z, k32, k63) = (self.s.m.i32(0), self.s.m.i32(32), self.s.m.i32(63));
        let fhi = self.s.m.bin(c, Bin::Add, fhi, k32);
        let low = self.s.m.cmp(c, pred::NE, lo, z);
        let r = self.s.m.select(c, low, flo, fhi);
        Ok(self.s.m.bin(c, Bin::And, r, k63))
    }

    /// Extend a host wave's result over the console's 64 lanes. A prefix
    /// also supplies its combining operation and the whole host wave's total.
    pub(super) fn halves_reduce(
        &mut self,
        op: Op,
        r: V,
        prefix: Option<(Bin, V)>,
    ) -> Result<V, Why> {
        let c = self.cur;
        self.exchange_site(self.cur_ir)?;
        let float = matches!(op, Op::AddF | Op::MulF | Op::MinF | Op::MaxF);
        let mine = prefix.map_or(r, |(_, total)| total);
        let bits = if float { self.as_int(mine) } else { mine };
        let f = self.console_flat();
        let (five, six, one) = (self.s.m.i32(5), self.s.m.i32(6), self.s.m.i32(1));
        let half = self.s.m.bin(c, Bin::LShr, f, five);
        let slot = self.xchg_slot(c, half);
        self.s.m.store(c, slot, bits);
        let c = self.xchg_barrier(c)?;
        let pair = self.s.m.bin(c, Bin::LShr, f, six);
        let lo_at = self.s.m.bin(c, Bin::Shl, pair, one);
        let hi_at = self.s.m.bin(c, Bin::Add, lo_at, one);
        let (lo_p, hi_p) = (self.xchg_slot(c, lo_at), self.xchg_slot(c, hi_at));
        let (lo, hi) = (self.s.m.load(c, lo_p), self.s.m.load(c, hi_p));
        let c = self.xchg_barrier(c)?;
        let (lo, hi) = if float {
            (self.as_float(lo), self.as_float(hi))
        } else {
            (lo, hi)
        };
        if let Some((bin, _)) = prefix {
            // The upper half's lanes also have every lane of the lower below.
            let upper = self.s.m.bin(c, Bin::And, half, one);
            let z = self.s.m.i32(0);
            let is_upper = self.s.m.cmp(c, pred::NE, upper, z);
            let combined = self.s.m.bin(c, bin, lo, r);
            return Ok(self.s.m.select(c, is_upper, combined, r));
        }
        let both = match op {
            Op::AddU | Op::AddF => self.s.m.bin(c, Bin::Add, lo, hi),
            Op::MulF => self.s.m.bin(c, Bin::Mul, lo, hi),
            Op::Or => self.s.m.bin(c, Bin::Or, lo, hi),
            Op::And => self.s.m.bin(c, Bin::And, lo, hi),
            Op::Xor => self.s.m.bin(c, Bin::Xor, lo, hi),
            Op::MinF | Op::MaxF => self.max_min_flushed(op == Op::MaxF, lo, hi),
            Op::MinU | Op::MaxU | Op::MinI | Op::MaxI => {
                let p = match op {
                    Op::MinU => pred::IULT,
                    Op::MaxU => pred::IUGT,
                    Op::MinI => pred::SLT,
                    _ => pred::SGT,
                };
                let t = self.s.m.cmp(c, p, lo, hi);
                self.s.m.select(c, t, lo, hi)
            }
            Op::AddH => return Err("a 16-bit wave reduction across the host's waves"),
        };
        // A missing upper half adds nothing: the lower half's result alone.
        Ok(match self.xchg_written(c, hi_at, 5) {
            Some(there) => self.s.m.select(c, there, both, lo),
            None => both,
        })
    }

    /// `ds_append` / `ds_consume` across a console wave split into two 32-lane
    /// host waves: gathers the 64-lane active count via [`Self::wide_ballot`],
    /// has the console wave's first active lane atomically update `LDS[m0 + offset]`
    /// once and publish the old value through `xchg[wave]`, and returns `outside`
    /// for inactive lanes.
    pub(super) fn wide_append(
        &mut self,
        guard: Option<V>,
        m0: V,
        offset: u32,
        op: crate::emit::bitcode::Rmw,
        outside: V,
    ) -> Result<V, Why> {
        let on = guard.unwrap_or_else(|| self.s.m.bool(true));
        let (lo, hi) = self.wide_ballot(self.cur, self.cur_ir, on)?;
        let c = self.cur;
        let i32t = self.s.t.i32;
        let nx = self.s.op(c, "unaryBits.i32", Attr::ReadNone, i32t, 31, &[lo]);
        let ny = self.s.op(c, "unaryBits.i32", Attr::ReadNone, i32t, 31, &[hi]);
        let n = self.s.m.bin(c, Bin::Add, nx, ny);
        let (z, k32, k63, six) = (
            self.s.m.i32(0),
            self.s.m.i32(32),
            self.s.m.i32(63),
            self.s.m.i32(6),
        );
        let flo = self.s.op(c, "unaryBits.i32", Attr::ReadNone, i32t, 32, &[lo]);
        let fhi = self.s.op(c, "unaryBits.i32", Attr::ReadNone, i32t, 32, &[hi]);
        let fhi = self.s.m.bin(c, Bin::Add, fhi, k32);
        let has_lo = self.s.m.cmp(c, pred::NE, lo, z);
        let lead_lane = self.s.m.select(c, has_lo, flo, fhi);
        let f = self.console_flat();
        let pair = self.s.m.bin(c, Bin::LShr, f, six);
        let my_lane = self.s.m.bin(c, Bin::And, f, k63);
        let has_any = self.s.m.cmp(c, pred::NE, n, z);
        let is_lead = self.s.m.cmp(c, pred::EQ, my_lane, lead_lane);
        let do_atomic = self.s.m.bin(c, Bin::And, has_any, is_lead);
        let o = self.s.m.i32(offset);
        let at = self.s.m.bin(c, Bin::Add, m0, o);

        let lead = self.begin_guarded(Some(do_atomic));
        let bc = self.cur;
        let two = self.s.m.i32(2);
        let idx = self.s.m.bin(bc, Bin::LShr, at, two);
        let lds = self.s.lds();
        let p = self.s.m.element(bc, lds, idx);
        let old = self.s.m.atomic(bc, op, p, n);
        let slot = self.xchg_slot(bc, pair);
        self.s.m.store(bc, slot, old);
        self.end_guarded(lead, &[]);

        let jc = self.cur;
        let jc = self.xchg_barrier(jc)?;
        let slot = self.xchg_slot(jc, pair);
        let r = self.s.m.load(jc, slot);
        let jc = self.xchg_barrier(jc)?;
        Ok(match guard {
            Some(g) => self.s.m.select(jc, g, r, outside),
            None => r,
        })
    }
}
