# B. Shaders: GPU cost, cost to make, and what is still missing

Repo: `<repo>/`, branch `integration`. HEAD moved while this was written: `0be6f6ed` ("Revert upstream PR #441") landed mid-read and shifted lines in `docs/native-host.md` (about 10 lines after line ~1100) and `crates/victory-metal/src/gfx.rs` (about 120 lines after line ~900). Citations below are against `0be6f6ed`. Doc citations use the current line numbers plus the section heading.

Legend: **[code]** checked in source. **[doc]** stated in the repo's docs, measurement not repeated. **[infer]** my reasoning, sometimes from general GPU or Metal knowledge, not settled by the repo.

---

## 0. Executive summary

1. **Title memory through a software page table, in every vertex, pixel and mesh program.** On the native host, `root_memory` is forced on for every non-compute stage (`crates/victory-shader/src/emit/lower.rs:963-974`). Every root-SRV access in a vertex, pixel or mesh/NGG program (all world vertex fetch) therefore becomes this chain of dependent loads: an L1 dword, an L2 pair (view index and start), a null-pair dword, a heap descriptor and then the data. That is about 4 extra loads in a dependent chain 3 deep, plus about 20 ALU ops per access (`lower.rs:7712-7830`). Compute keeps direct views, except programs that compute addresses (BVH walks and pointers in memory).
2. **16-bit float math is emulated in f32 with software rounding.** Every f16 result goes through `narrow16`, a bit-exact f32-to-f16 rounding of about 45 IR ops (`lower.rs:3812-3885`). A `v_pk_*_f16` does this twice (`lower.rs:10984-11060`). No native `half` type is emitted. For half-heavy RDNA2 code this is likely the largest ALU blow-up per instruction [infer from code]. Its share of a frame is unmeasured.
3. **Ray tracing is fully software and mostly not running yet.** `image_bvh*_intersect_ray` is one RDNA2 instruction and becomes a box or watertight-triangle test in ALU, with node loads through the page table (`crates/victory-shader/src/emit/lower/bvh.rs:1-47`, `:272`). The passes that use it run zero groups most frames: their record writer `eee76bf6265f33bb` is refused (`docs/native-host.md:1733`, ExecuteIndirect section). **Today's frame is artificially cheap here.**
4. **Wave64 on 32-lane SIMDs.** No extra cost unless a program reads across the two 32-lane halves (`lower.rs:985-1078`). Where it does, each cross-half op costs one store, two threadgroup barriers and one or two threadgroup loads (`crates/victory-shader/src/emit/lower/halves.rs:56-65,191-340`). Lockstep adds two barriers around every LDS write and a predicate select on every guarded register write. About 15% of compute shaders asked for 64-lane semantics in the Wine corpus (`docs/metal-backend.md:242-266`).
5. **Every dispatch is serial, and every indirect record adds a GPU "gate".** Compute encoders are `computeCommandEncoder()` (serial dispatch type), and the title's `ResourceBarrier`s are ignored on macOS (`crates/victory-gpu/src/list.rs:621-670`, `#[cfg(windows)]` only). Every indirect dispatch and indirect draw is preceded by a 1-thread gate dispatch, two buffer memory barriers and a **new `MTLBuffer` allocation** (`crates/victory-metal/src/gfx.rs:2890-2939, 2984-2993, ~3196-3230`). The G-buffer alone has about 840 indirect mesh draws a frame (`docs/native-host.md:2351`), so about 840 gates.
6. **DXIL is not optimised by us.** The only clean-up is dead-value removal and empty-block folding (`crates/victory-shader/src/emit/bitcode.rs:561-586, 763-823`). The converter is called with a root signature, the `BoundsCheck` compatibility flag always on, and nothing else (`crates/victory-metal/src/msc.rs:71-74, 455-535`; `crates/victory-gpu/src/native/list.rs:377-382`).
7. **Refusals hide real GPU work.** The ray-traced passes are missing. So are one G-buffer culler pair (`898d9c1a5605ad81`), a G-buffer pipeline dropped 126 times a frame (`b94321581f232286`), and seven G-buffer pipelines that crash Metal's compiler every run. All of these are expensive kinds of work.

---

## 1. The pipeline: GFX10 bytes to a Metal pipeline state

### 1.1 Stages
| Stage | Where | Notes |
|---|---|---|
| Container from title pieces | `pipeline::create_compute_pieces`, `graphics::container` (`docs/native-host.md:797-808`) | Compute comes from device slot 0x218. Graphics comes from 0x1c8 slots (guessed path). |
| Structurisation `range::build` | `crates/victory-shader/src/emit/mod.rs:531-536` | Most of the translation time: 0.2-0.6 s for large compute shaders (`docs/ROADMAP.md:13`; `docs/native-host.md:450`). |
| Resource tracking and IO | `mod.rs:540-543` | |
| Lowering to DXIL (`lower_graphics`) | `mod.rs:693-718` | Can run **again**: with `keep_lanes_to_end` after a divergent-exchange or split-LDS refusal (`mod.rs:697-706`), with `structure::killing` for discards (`mod.rs:710-716`), then in lockstep after any refusal of a one-wave group (`mod.rs:571-576`, `lockstep.rs:44-53`). A refused shader can be structured up to 3 times. |
| DXIL to metallib (MSC) | `msc.rs:347-383, 455-535` | Disk-cached by DXIL, entry, root layout text and converter id (`msc.rs:358-371`). |
| Metal pipeline compile | `victory-metal/src/archive.rs`, `metal.rs:286-287` | `MTLBinaryArchive` with `FailOnBinaryArchiveMiss` (`archive.rs:94-161`). `shouldMaximizeConcurrentCompilation` is on. |

### 1.2 What is cached, and how it is keyed [doc + code]
- **Translations** go in `native-shaders/<build>/translated/`. The key is the container bytes, the `Options` text, `SOURCE_HASH` (translator sources, compiler version, relevant `Cargo.lock` entries), the encoding, the loop limit and the translator switches (`docs/native-host.md:441`; `crates/victory-gpu/src/shader_cache.rs:141-202`). Refusals are cached too. Any change under `victory-shader` makes the cache cold.
- **Metallibs** go in `metal/`, keyed by DXIL, entry, layout and converter path/size/mtime (`msc.rs:358-371`; `docs/native-host.md:442`).
- **Pipeline states** go in `metal/pipelines-<gpu>.metalarchive`. The archive is written by a thread every 5 s, about 0.5 s a write, under a lock that lookups share (`docs/native-host.md:444`). Metal discards the archive on an OS update.
- **First-bind list and kept containers** order prewarm and feed the offline warm-up (`docs/native-host.md:450-451`).
- **Not warmed:** translations asked for by how a shader is drawn (rectangle lists, `extra_params`, `thread_counts`, `integer_targets`, dual source). Libraries and pipelines are not warmed offline either (`docs/native-host.md:451`, "Not covered").

### 1.3 Prewarm pool [doc]
The pool has the performance cores minus two, at lowest default-QoS priority; `VICTORY_PREWARM_WORKERS` sets the count. Each registered shader's `Shader::native()` runs as the title creates it. Measured cold on an M5 Pro, about 21,600 shaders took about 640 CPU-s, two thirds in the ~700 compute shaders of 64 KB or more. A full warm-up on all cores took 67.9 s for 17,469 translated and 4,127 refused (`docs/native-host.md:450-451`). Pipelines compile on `pipeline-compile` threads (as many as cores, newest request first) (`docs/native-host.md:445`).

### 1.4 What can still stall the game's thread [doc + code]
- **Translation not done yet.** The bind waits on the `OnceLock` or does the translation itself (`docs/native-host.md:450`).
- **Frame budget.** Each frame gets 10 s of wall time from its first new pipeline (`crates/victory-gpu/src/prewarm.rs:64`). After that the frame waits 20 ms per pipeline (`crates/victory-gpu/src/native/glue.rs:1130-1131`). After that the draw or dispatch is **put off**: dropped this time, picked up later (`docs/native-host.md:445`). That is a correctness hole on a cold run, not a stall.
- **Metal compiles.** About 0.58 s per compute pipeline and 0.76 s per pixel pipeline on average under 8 threads, up to 15 s in a cold world frame, with a 60 s deadline (`docs/metal-backend.md:278-280`; `docs/native-host.md:445`).
- **MSC conversion.** About 84 ms average per compute shader, 32 ms pixel, 13 ms mesh (`docs/metal-backend.md:278`).
- **Compiler crashes.** Each costs about 0.7 s on macOS 27 and spends the frame's budget (`docs/native-host.md:448`).
- **Variant translations inline** (extra params, rect lists, thread counts). One took 114 s in a world frame before they were put off to a `shader-put-off` thread (`docs/native-host.md:450`).
- **The title's watchdog** fires 30 s into a frame (`docs/ROADMAP.md:11-14`). Warm runs that still hit it had no shader work in the stall (`docs/native-host.md:447`, "Warm runs that still hit…").

### 1.5 Counts for a world load [doc]
- About 21,600 shaders registered. About 17.5k translate and about 4.1k are refused (whole-game set, not world only) (`docs/native-host.md:451`).
- The first world frame binds about 1,100-1,300 pipelines (`docs/ROADMAP.md:12`; `docs/native-host.md:450`): about 210 compute and about 800 render or mesh (`docs/native-host.md:445`).
- Graphics pipelines multiply by target formats and strides (`Pipe::Guess`, cached per formats and strides; `docs/native-host.md:817`) and by integer-target variants (`docs/native-host.md:812`).
- 7,718 of 8,841 vertex pieces are NGG and run as mesh shaders (`docs/native-host.md:833`).
- The Wine-era corpus had 7,272 unique DXIL, with an average compute DXIL of about 190 KB (678 MB for 3,549 compute) (`docs/metal-backend.md:242-248`).

[infer] On the M5 Ultra a cold everything run is roughly 1,300 pipelines × about 0.7 s, so ~900 CPU-s of Metal compiles plus ~640 CPU-s of translation. That is about a minute of wall time on 36 cores if Metal's compiler service scales. Warm, with the archive filled, it should be close to zero. The plan should treat "warm cache including archive" as a precondition for any fps measurement.

---

## 2. Run-time GPU cost of the generated code

### 2.1 Wave64 console waves on 32-lane SIMDs

**When the split costs nothing [code].** Thread count is the console's: one thread per console lane, and groups are never enlarged (`halves.rs:5-8`). A wave64 compute program is marked `console_lanes` only if it uses lane-crossing instructions or treats lane masks as data. The list is `ds_swizzle`, `*permute*`, `v_permlane*`, `v_mbcnt`, `v_readlane`/`v_writelane`, `ds_append`/`ds_consume`, `*addtid*`, DPP, masks read as data, or guards on opaque or constant lane masks (`lower.rs:985-1022`). Otherwise it is emitted with no `WaveSize`, no exchange array and no barriers (`lower.rs:1053-1078`). Within a half, DPP rows, quads, `ds_swizzle`, `ds_bpermute`, `v_mbcnt`, `v_writelane`, lane-bit tests and per-half `v_readfirstlane` are native (`halves.rs:9-13`; `docs/native-host.md:759`). So "avoid the split for waves that never cross" is **already done**.

**When it costs [code].** `halves` is set when the group has more than 32 lanes and the program has console lanes, whole-wave sections, or runs in lockstep (`lower.rs:1056`). Then it declares `WaveSize(32)` and an `xchg` group-shared array of one dword per thread (`lanes.next_multiple_of(64)` dwords; `lower.rs:1063-1075`). Each cross-half operation costs:

| Operation | Cost on host | Source |
|---|---|---|
| Ballot of a mask read as data (`wide_ballot`) | `waveActiveBallot`, 1 TGSM store, **barrier**, 2 TGSM loads, **barrier** | `halves.rs:191-218` |
| `v_readlane` of a lane in the other half (`wide_read_lane`) | 1 store, **barrier**, 1 load, **barrier** | `halves.rs:221-253` |
| Whole-wave reduction or prefix across halves (`halves_reduce`) | 1 store, **barrier**, 2 loads, **barrier**, combine | `halves.rs:280-340` |
| `ds_append`/`ds_consume` (`wide_append`) | a `wide_ballot` (2 barriers), then one LDS atomic by the lead lane, then **barrier**, load, **barrier** | `halves.rs:347-402` |

Each barrier is DXIL `barrier(1|8)`, a group sync with a groupshared fence (`halves.rs:56-65`). That is a **whole-threadgroup** barrier: a 256-thread group (4 console waves) waits on all 8 SIMD groups for one console wave's ballot. On the console a ballot or readlane is one SALU or VALU instruction with no sync. [infer] On Apple GPUs a threadgroup barrier is cheap when everyone is already there, but it kills latency hiding across SIMD groups. In a reduction-heavy shader, 2 barriers per op can dominate.

- **LDS within one console wave.** A one-wave group of more than 32 lanes that shares LDS without barriers (the console runs the wave in lockstep) gets barriers inserted (`split_wave_barriers`, `lower.rs:1033-1048`). If they cannot be placed, it is refused (`SPLIT_LDS`, `lower.rs:1059-1061`).
- **Lockstep fallback.** Used only after a refusal, for groups of 64 lanes or fewer by default (`lockstep.rs:44-53`). Every thread follows the console wave's PC. Every guarded register write becomes a keep-old-value select. **Two group barriers wrap every LDS write** (`lockstep::lds_barriers`, `lower.rs:1041-1043`; `docs/native-host.md:761`). [infer] That roughly doubles ALU on simple ops and makes LDS-heavy loops barrier-bound.
- **`VICTORY_LOCKSTEP_WAVES=1` (off by default).** Groups of several console waves use `pair_barrier`: a fence, an atomic add on a TGSM counter, then a spin of atomic ORs until the count reaches the target (bounded at 2^20 polls), then a fence (`halves.rs:99-143`). It rests on a guess that SIMD groups make forward progress while one spins (`halves.rs:95-97`). [infer] It is costly if contended, and it is unmeasured on a corpus (`docs/native-host.md:791`).
- **Scale.** In the Wine corpus, 528 of 3,549 compute shaders (14.9%) asked for 64-lane waves (`docs/metal-backend.md:257-266`). That is the set that may pay the exchange. Which of them run per world frame, and how many exchanges each has, is unmeasured.

### 2.2 Reads of title memory

**Page table layout [code].** It is `t0` in the memory space. Level 1 has 4096 dwords for address bits 28-39. Level 2 blocks have 4096 two-dword entries (a heap index of a raw SRV/UAV pair, and the start address low dword) for 64 KiB pages (`emit/mod.rs:124-149`; `crates/victory-gpu/src/native/addr.rs:133-170`).

**Per access, with `zero_copy_memory` [code, `lower.rs:7775-7830`]:**
1. ALU: shift/or for the L1 index, a range compare and select (~6 ops).
2. `rawBufferLoad` of the L1 block number.
3. ALU: page index, entry address (~6 ops).
4. `rawBufferLoad` of the view index, then `rawBufferLoad` of the start, both dependent on step 2.
5. `rawBufferLoad` of the null pair's index (block 0, entry 0). This is the same address every time. [infer] It is probably hoisted or CSE'd by MSC or Metal, but our emitter does not.
6. `createHandleFromHeap(view, nonuniform=true)` with a clamp compare and select (`shader.rs:584-612`). MSC then loads the 24-byte descriptor from the heap buffer [infer: MSC's `IRDescriptorTableEntry` layout, `docs/metal-backend.md:194-197`].
7. The data load at `lo - start`. Global loads issue one `rawBufferLoad` per dword with align 4 (`lower.rs:1350-1374`). MUBUF loads are vectorised with a channel mask (`lower.rs:15480-15509`).

That is **about 4 extra memory loads, 3 deep, and about 20 ALU ops per access, one lookup per access** (`lower.rs:7710-7711`, "shortcut: one lookup per access"). Lookups are not cached across accesses, even with the same base.

**Who pays [code].**
- `root_memory` is true if the program computes addresses (`MEMORY`/`USER_DATA` scalar sources), uses `image_bvh*`, or is **any vertex, pixel or mesh program on the native host** (`lower.rs:963-974`). The comment there says why: title pages are mapped in descending pool order, so a root view is not linear.
- Root views of such programs go through `raw_view` to `memory` (`lower.rs:2846-2869`). So every vertex fetch of an NGG mesh program (the world's geometry, `docs/native-host.md:2355-2358`) pays the chain.
- Compute keeps direct root views with no lookup: one heap handle and an offset from user data (`lower.rs:2746-2790`).
- Computed compute buffers, BVH nodes and "undeclared SGPR addresses" use the table (`docs/native-host.md:821, 829`).

**Other per-access tables [code].**
- **View-stride table.** Every buffer descriptor taken from the resource heap itself adds one `rawBufferLoad` of the stride table plus a compare and select to the null view (`buffer_guard`, `lower.rs:8869-8898`). Structured access by index without a stride adds one more (`view_stride`, `lower.rs:8563-8603`).
- **View addresses** `t1`: one load per descriptor dword read as data (`lower.rs:7851-7919`). It is rare: 44 programs in the boot set (`docs/native-host.md:1982`).
- **Heap index clamp.** A compare and select on every heap handle (`shader.rs:598-602`).
- **Bindless descriptors from title memory** at an address in a root constant are still **refused** (`docs/ROADMAP.md:36`).

**Linear versus paged views [code].**
- Heap buffer views are bound directly as views of the pool buffer when the range is linear, or as a no-copy wrap of the title's own pages (`title_alias`) when it is not (`docs/native-host.md:1874-1956`). So heap views cost one descriptor load, like the console. A view with a gap is a null view.
- The page table is rebuilt into a **new Metal buffer** whenever the pool-table generation changed (`crates/victory-gpu/src/native/host.rs:1904-1924`). The pool table changed about 2,600 times a second in one run (`docs/native-host.md:1946`). So it is rebuilt about once per submission that binds a memory-using shader. That is host CPU and allocation cost, not shader cost; its size is unmeasured.

**Correctness caveat that may change cost.** A page not wholly inside one 16 KiB mapping reads as null. An access's later dwords past a page boundary come from the pool, not the next title page (`docs/native-host.md:2361-2363`). Fixing that per dword would add more lookups.

### 2.3 Instructions that become many

| Console | Host | Expansion | Source |
|---|---|---|---|
| Any f16 result (`v_add_f16`, `v_fma_f16`, `v_*_f16` VOP1/2/3) | f16 to f32 with `legacyF16ToF32`, the op in f32, then **software** f32-to-f16 rounding (`narrow16`: sign, rebias, round to nearest even, overflow, inf, denormal path) | about 45-55 IR ops per result | `lower.rs:10576-10660`, `3812-3885` |
| `v_pk_*_f16` (2 halves) | per half: extract (shift/and) per source, convert, op, `narrow16`, then pack | about 100 IR ops | `lower.rs:10984-11060` |
| `v_max_f32`/`v_min_f32`/`med3`/`min3`/`max3` | `ftz` on both operands (bit test and select), the op, then a signed-zero fix-up (or/and/compare/select) | about 12-14 ops | `lower.rs:3753-3792` |
| `image_bvh_intersect_ray` (1 hardware op) | box node: 32-dword node load through the page table, 4 boxes × 3 axes of slab tests, a 5-compare sorting network. Triangle node: watertight Woop test | dozens to more than 100 ALU plus a lookup chain | `lower/bvh.rs:1-47, 272` |
| `v_readlane`/ballot across halves | TGSM round trip plus 2 barriers | see 2.1 | `halves.rs` |
| Typed-format vertex/buffer fetch (`tbuffer_load_format_*`) | raw dword loads plus in-shader format conversion | a few ops per channel | `emit/mod.rs:48-57`; `format_load` `lower.rs:8101` |
| `global_load_ushort` at byte 3 | 2 dword loads plus a join (always issues the second load) | ×2 loads | `lower.rs:15410-15458`; `docs/native-host.md:827` |
| One of two immediate samplers chosen by uniform flow | **both samples run**, then one is selected | ×2 sampling | `emit/mod.rs:27-29` |
| Rectangle list (vertex-ID form) | the vertex body lowered **3 times per invocation**, 4 vertices per rectangle | about 4× vertex work (fullscreen passes only) | `docs/native-host.md:2293-2305` |
| Loops | per-lane iteration counter and compare against 2^14 | about 2 ops per iteration | `lower.rs:2065`, `16147-16162` |
| NGG vertex programs | Metal mesh shaders, 128-thread groups, max vertices = max primitives = 128 (guess) | [infer] mesh output memory sized to the maxima; 28 meshes were too large for Metal (more than 32 KB) in the Wine corpus | `docs/native-host.md:833`; `docs/metal-backend.md:267-269` |
| `thread_counts` dispatches | whole groups rounded up; extra lanes run with EXEC off | small | `docs/native-host.md:1745-1772` |

[infer] Scalar (SALU) work, which co-issues for free on RDNA2, is lowered per thread. It is free only where Metal's compiler proves it uniform. The repo does not measure this.

### 2.4 Is the DXIL optimised? Converter options

- **Our emitter [code].** `Module::live` keeps instructions reachable from side effects and branch conditions (`bitcode.rs:561-586`). `plan` drops unreachable blocks and folds empty blocks (`bitcode.rs:763-823`). Unused globals and functions are removed (`bitcode.rs:713-747`). There is **no** CSE, constant folding (`bin` just pushes: `bitcode.rs:406-409`), load hoisting or redundant-lookup removal. Constants are created inline, and only branches on a constant are folded at layout (`bitcode.rs:588-591`).
- **MSC options [code, `msc.rs:455-535`].**
  - `IRCompilerCreate`.
  - Optional dual-source blending.
  - `IRCompilerSetGlobalRootSignature`: a v1.1 descriptor with `CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED | SAMPLER_HEAP_DIRECTLY_INDEXED` and static samplers (`msc.rs:125-165`).
  - `IRCompilerSetCompatibilityFlags(BOUNDS_CHECK)` whenever a layout is given (`msc.rs:489-491`). Translated shaders always ask for it (`crates/victory-gpu/src/native/list.rs:377-382`).
  - Entry point name.
  - Nothing else: no minimum GPU family or deployment target, no validation flags, no stage-in mode change, no other compatibility flags.
  - [infer, general knowledge of MSC] MSC runs its own LLVM pipeline when lowering DXIL to AIR, and Metal's backend compiler optimises again at pipeline creation. Pure ALU redundancy is therefore likely partly cleaned up. Bounds checking, loads through `nonuniform` heap handles, and loads across barriers or atomics are where downstream compilers are weakest.
  - [infer] The `BoundsCheck` flag makes MSC guard raw buffer accesses against the descriptor's size. Almost every access in translated code is a raw buffer access. So this is a per-access compare and select (and possibly a metadata load) on top of the translator's own clamps.

---

## 3. Refusals: what they do and what is missing

**What a refusal does [code + doc].** A refused shader yields no host pipeline. Its draws and dispatches are dropped and counted ("native host drops work: a draw or dispatch with no host pipeline", `docs/native-host.md:999-1010`). Other drops: an unset root parameter, unmapped memory, no target, or a failed prep drop one command (`crates/victory-gpu/src/native/host.rs:2796-2884`). Pipelines put off for compiles are dropped that frame (`docs/native-host.md:445`). Indexed and indirect rectangle lists, mesh/vertex mismatches and multi-argument command signatures are dropped (`docs/native-host.md:1737-1741`). Host-level refusals are "needs write marks" and page-table use in an unsupported pipeline (`crates/victory-gpu/src/native/shaders.rs:138-149`).

**Remaining refusal classes [doc, `docs/ROADMAP.md:33-41`].**
1. A bindless descriptor loaded from title memory at an address in a root constant.
2. A lane-mask join of an untracked mask. Measured inside lockstep's set: 53 of these, plus 51 for "a scalar operation not modelled" (`docs/native-host.md:765`).
3. Cross-lane ops or LDS between host waves inside real per-lane branches, in groups of several console waves. These need if-conversion, or `VICTORY_LOCKSTEP_WAVES=1`, which is off and unmeasured (`docs/native-host.md:767-791`).
4. Whole-wave section steps the simulator does not model (`docs/native-host.md:1597-1630`).
5. Other refusals the docs name: view-address fields the table gives as 0 (a buffer's swizzle; `docs/native-host.md:1953-2050`), buffer dwords 2-3 and image dwords 5-7 read as data (`docs/native-host.md:2051-2080`), comparison samples at an explicit level, bias or gradient (`docs/native-host.md:824`), 16-bit wave reductions in some shapes, `a16` BVH rays (`bvh.rs:85-87`), and stores or atomics through computed descriptors (`docs/native-host.md:829`).
6. After translation: mesh pipelines over 32 KB of output, and **Metal compiler crashes on seven G-buffer pipelines** (`vertex a1785729710c22b3 pixel 80b896aafd2ec5f4` and six others, refused every later run; `docs/native-host.md:448`).
7. Counts: unique refused in the story load fell from 526 to about 150 (`docs/ROADMAP.md:35`). The brief's M4 Pro figure is 47 refused shader sets. I could not find the run behind that number.

**What matters for a correct and complete world frame [doc; weight is infer].**
- **Ray-traced passes, likely heavy.** Writer `eee76bf6265f33bb` (16×16 lanes, wave64) is refused as "a cross-lane operation between host waves in divergent code". So the indirect records of `0af6bb55602abf70`, `52f01bcb9deb1536`, `67662685792cf604` and `caa50df725bcb2cb` usually say 0 groups, and the pass does not run (`docs/native-host.md:1733`). 13 of the 88 holders of the record buffer are dropped. Its test shape exists for `VICTORY_LOCKSTEP_WAVES=1` (`crates/victory-gpu/src/native/split_wave_tests.rs:2445`), but whether the real shader translates with the switch is not measured. Once it runs, these passes pay the software BVH cost of 2.3.
- **G-buffer geometry.**
  - 135 of 869 G-buffer draws in a traced window were dropped for want of a pipeline, 126 of them `b94321581f232286` (`docs/native-host.md:2352-2354`).
  - Culler `898d9c1a5605ad81` stays refused, so its partner's mesh records stay at 0 groups (`docs/native-host.md:1807-1870`).
  - The seven pipelines that crash Metal's compiler are missing too.
  - Missing meshes means missing mesh-shader, page-table and pixel work.
- **The lighting chain.** Compute `9e5a12054881a74d` is the only writer of a 1280×720 R11G11B10 target (`docs/native-host.md:433-435`). After the fixes there it translates (`docs/native-host.md:435`); I could not confirm it runs in the world.
- **Cold-run "put off" drops** (thousands of pipelines on the first world frame) make early frames cheap. Measure on a warm cache only.

[infer] A plan to reach 33 ms should assume GPU time per frame **rises** once the ray-traced, culler and missing G-buffer work runs. RT especially, since every box and triangle test is software with page-table node loads.

---

## 4. Dispatch count and fixed per-dispatch cost

**Does the host multiply console dispatches? [code]**
- `Dispatch` becomes one `Cmd::Dispatch`. A zero-group dispatch is skipped (`crates/victory-gpu/src/native/list.rs:1656-1711`).
- `DispatchX` with thread counts is one dispatch of rounded-up groups (`native/list.rs:1663-1667`).
- `ExecuteIndirect` gives one command per record. The title passes `max` 1 (`docs/native-host.md:1717-1729`).
- No split per console wave, per lockstep step or per record beyond that.
- **What the host adds:**
  - **One gate dispatch per indirect dispatch**, encoded in the same serial compute encoder, with `memoryBarrierWithScope(Buffers)` before and after (`gfx.rs:2890-2939, 2984-2993`).
  - **One gate dispatch per indirect draw**, in a separate compute encoder before each render pass that has any (`gfx.rs:~3196-3230`).
  - **A new `MTLBuffer` per gate, every frame** (`gfx.rs:2899-2907`). The code notes this as a shortcut (`gfx.rs:~2886-2889`).
  - Depth-twin blit passes before compute groups (`host.rs:2964-2982`).
- So **the ~8,200 dispatches are most likely the title's own count**, plus about one gate per indirect record (about 840+ a frame for G-buffer mesh draws alone). I could not tell whether the M4 Pro figure counted gates: the `VICTORY_TRACE_COMMITS` compute label lists only the title's dispatches (`gfx.rs:3026-3047`).

**Ordering and overlap [code].**
- All consecutive dispatches of a submission go into one serial `computeCommandEncoder()` (`host.rs:2755-2771, 2886-2907`; `gfx.rs:2965`).
- Every encoder waits on and updates one ordering fence (`gfx.rs:2969, 3024, 3277, 3608`). Compute, render and blit passes in a submission therefore never overlap.
- `ResourceBarrier` is ignored on the native host: the native branch is `#[cfg(windows)]` (`crates/victory-gpu/src/list.rs:621-670`).
- [infer, Metal semantics] A serial encoder runs each dispatch after the previous one completes, so each of about 8,200 dispatches pays a drain and fill. With many small dispatches (culling, BVH builder node writers, tile classifiers) this tail cost can be several ms a frame. It needs measuring (5.3).

**Per-dispatch host cost.**
- **CPU prep** (`host.rs:2545-2618`):
  - `remirror_tables`: compares up to 16 or more records of 12 dwords per bound table and re-mirrors changes (`host.rs:1659-1704`).
  - `materialize_typed_buffers` (`host.rs:1710-1776`).
  - `translated_args`: builds the user-data block, resolves root views and the stride table (`host.rs:1780-1869`).
  - `memory_args`: the page-table rebuild check, `write_pairs` (`host.rs:1995-2011`).
  - `view_address_args`.
  - Heap-range pushes.
  - The command itself clones the whole compute root state (`native/list.rs:1701-1709`).
- **Encoder** (`gfx.rs:2984-3021, 942-972`):
  - `setComputePipelineState`.
  - `useResidencySet` per heap (deduped per command buffer).
  - `setBytes` of the root block (up to 4 KiB).
  - Two `setBuffer` for the heaps.
  - `useResource` per pool buffer not already resident.
  - For an indirect dispatch, a gate (pipeline switch, 4 binds, 2 barriers, a new buffer).
- **Per draw:** the same, plus full render state every draw (pipeline, cull, winding, fill, depth clip, depth bias, depth-stencil), with no redundant-state filtering (`gfx.rs:~3334-3369`). Root bytes and heap buffers are set for both stages (`gfx.rs:974-1029`).

---

## 5. Opportunities

Each is listed with what it needs, what it risks and how to measure it. Ordered by my estimate of payoff for the world frame on one M5 Ultra.

### 5.1 Stop page-table walks on linear runs (vertex, pixel and mesh root views; computed compute addresses)
- **What.** At bind time the host already knows how far a root address stays linear in one pool. `addr::linear_run` is used today only by `VICTORY_TRACE_ROOT_SPAN` (`docs/native-host.md:640`). Pass a per-root "linear length" and a direct view in user data. The shader tests `offset < linear_len` (uniform per draw for the base, per lane for the offset) and takes one direct load, falling back to the table walk otherwise. Alternatively bind a `title_alias` wrap for the root range, as heap views already do with `follow_title_pages` (`docs/native-host.md:1889-1946`), and drop `root_memory` for those programs.
- **Needs.** A translator option and user-data slots. Host logic in `translated_args`/`memory_args`. The root views' extent: console root views have no size, so the linear run or the wrap length must bound it.
- **Risks.** Stale wraps if the title remaps under a bound view (the docs show wraps keep old pages; `docs/native-host.md:1919-1945`). Wrong data past a too-long linear run. Metal counts every wrap in `currentAllocatedSize` again.
- **Measure.** Per-pipeline GPU time with `MTLCounterSampleBuffer` timestamps or an Xcode GPU capture on the local machine (no data leaves it), G-buffer pass time before and after, and `VICTORY_TRACE_ROOT_SPAN` to see how many root views are linear. Expected: removes about 4 dependent loads per vertex attribute in about 840 mesh draws a frame [infer].
- **Bigger version.** Real 64-bit pointers need an MSL or AIR backend; DXIL has no pointers (`docs/metal-backend.md:144-162`). That is a large project.

### 5.2 Native 16-bit floats (and a cheaper `max`/`min`)
- **What.** Emit DXIL `half` for f16 VALU and packed ops: SM 6.2 native 16-bit types, the module flag, and `min16`-free `half`. MSC maps these to Metal `half`, which Apple GPUs run natively [infer, general knowledge]. Keep the bit-exact `narrow16` only where an operation's rounding mode (`mode16`) or denormal handling differs from IEEE round-to-nearest. Likewise skip `ftz` and the signed-zero fix-up in `max_min` where the operands are provably not denormal or zero, or accept the host's behaviour behind a switch.
- **Needs.** Bitcode support for the `half` type and `i16`, and a decision per op on exactness.
- **Risks.** Last-bit differences against the console (f16 denormals on Apple: unknown to me), and visual changes. Corpus sweeps show "output changed" on every half shader, so value tests are needed on Metal (as in `split_wave_tests`).
- **Measure.** Count `v_*_f16` and `v_pk_*` per world-frame shader from a corpus sweep (`--show`), then GPU time per pipeline before and after. Gate on screenshots compared locally.

### 5.3 Concurrent dispatch with the title's own barriers; batched gates
- **What.**
  - (a) Record the title's `ResourceBarrier`s (UAV, transition, aliasing) in `NativeList` instead of discarding them (`list.rs:621-670`).
  - (b) Encode compute with `MTLDispatchTypeConcurrent`, with `memoryBarrierWithScope` only at the title's barriers. Or use Metal 4 compute encoders, which have explicit barriers [infer: Metal 4 API].
  - (c) Gate all indirect records of a pass in **one** dispatch into one sub-allocated ring buffer, as the code's own comment suggests (`gfx.rs:~2886-2889`), with two barriers per pass instead of two per record and no `newBufferWithLength` per record.
- **Needs.** The console barrier semantics: `barrier_groups` (slot near `list.rs:2165`) and the console's "actions" return.
- **Risks.** Hidden ordering the title gets for free on console. The console's barrier between dispatches may be implicit in ways D3D12.X hides. Races show up as flicker or corrupted culling records. Keep a switch back to serial.
- **Measure.** GPU time per command buffer (`VICTORY_TRACE_COMMITS` already logs GPU time per command buffer), dispatch count against GPU time, and a frame capture's occupancy timeline.

### 5.4 Cheaper exchange between host waves
- **What.**
  - Ping-pong the `xchg` array (two dwords per thread). An exchange's trailing barrier only guards against the next exchange overwriting a slot not yet read. With alternating buffers, the next exchange's leading barrier already orders it. That halves barriers per cross-half op (`halves.rs:202-208, 240-247, 296-302`).
  - Batch exchanges in the same block, such as a ballot and a reduction, into one round trip.
  - For lockstep, drop the barrier *before* an LDS write where no other-half read of that word can be pending (analysis like `barrier_reads`).
- **Needs.** TGSM sizing: on Apple, 32 KiB per threadgroup [infer, general knowledge]. Console groups may use up to 64 KiB of LDS. The repo has no check of LDS plus `xchg` against Metal's limit; I did not find one.
- **Risks.** Subtle sync bugs. The existing Metal value tests (`split_wave_tests.rs`, about 2,500 lines) cover the shapes.
- **Measure.** Count exchanges per shader in the translator (a counter in `HostShader` stats), and GPU time on the culling and prefix-sum shaders.
- **Alternative.** Two console lanes per host thread: no barriers, but double the registers and a rewrite of the one-lane-per-value lowering (`docs/metal-backend.md:742-744`). Not recommended now.

### 5.5 Make missing work run, then budget for it
- `eee76bf6` and the other multi-wave cross-lane refusals: measure `VICTORY_LOCKSTEP_WAVES=1` on a corpus sweep, as `docs/native-host.md:791` asks. Do it before planning fps.
- The seven compiler-crash G-buffer pipelines: the crash is the pipeline's own (`docs/native-host.md:448`). Bisect which DXIL construct crashes the compiler service, or try MSC options (minimum GPU family or deployment target) that change the AIR.
- `b94321581f232286`, `898d9c1a5605ad81`: find their refusals from a `VICTORY_DUMP_REFUSED` corpus.
- Software BVH cost: once RT runs, it is a primary GPU cost. Options are box16 and triangle-test micro-optimisation, hoisting the per-ray inverse and origin, and one node lookup per traversal step rather than per field. Apple's hardware RT is not usable by a title-driven traversal over console nodes [infer].

### 5.6 A real optimisation pass on our side
- **What.** Value numbering and CSE in `bitcode::Module`: the many identical `m.i32` constants, repeated `heap_handle`s, the null-pair load, repeated user-data extracts. Constant folding in `bin`, `select` and `cmp`. Page-lookup CSE for accesses with the same base and an offset provably in the same 64 KiB page (vertex attributes of one vertex: base plus small constant offsets).
- **Needs.** An SSA pass over `bitcode::Module` before `plan`. The emitter already has `live`.
- **Risks.** Low. Every output fingerprint changes; corpus `compare.sh` reports "output changed" everywhere, so pair it with Metal value tests.
- **Measure.** DXIL size and MSC time per shader (the corpus sweep already records ms), plus `metal-objdump` instruction counts on converted libraries. [infer] The GPU gain is uncertain because downstream LLVM does some of this. The sure gains are smaller DXIL (about 190 KB per compute shader) and faster MSC conversion.

### 5.7 Turn off `BoundsCheck` where the translator already bounds
- **What.** The translator clamps heap indices and routes misses to null views of size 0, which is why bounds checking is on (`native/list.rs:379-380`). Views of pool buffers through the page table are whole-pool views. Test whether the null view and pool views stay safe without MSC's check, per shader class.
- **Risks.** A GPU fault or a hang on an out-of-range raw access, which is fatal for a run.
- **Measure.** A/B the GPU time per pipeline; validate with Metal's shader validation layer locally.

### 5.8 Pipeline creation: fill the archive once, warm the variants
- The binary archive exists (`archive.rs`). On one fixed machine the plan can afford a "pre-flight" run that visits the world with every pipeline compiled and archived. It can also extend the warm-up to the variant translations (rect list, extra params, thread counts, integer targets), which are not warmed (`docs/native-host.md:451`).
- Make archive lookups not share a lock with the 0.5 s archive write (`docs/native-host.md:444`).
- Measure `put_off` counters and `pipelines put off` lines staying 0 on the second run.

### 5.9 Specialising on constants: low priority
Function constants exist in MSC 3.0 and later (`msc.rs:227-230`). Specialising root constants per draw would multiply pipelines and compile stalls. Only consider it for a handful of hot full-screen passes after profiling.

---

## 6. What I could not determine
- Per-pipeline GPU time in the world. No profile in the repo splits the M4 Pro's 146 ms of GPU time by pass or pipeline. All cost multipliers above are instruction counts, not measured time.
- How the brief's 8,200 dispatches, 4,300 draws and 47 refused sets were counted (gates included or not), and from which run.
- How many world-frame shaders use f16, cross-half exchanges, page-table reads or BVH instructions, and how often each executes.
- Whether MSC or Metal CSE the null-pair load, hoist page lookups, or scalarise SALU-derived values.
- Whether any title shader's LDS plus the `xchg` array exceeds Metal's threadgroup memory limit.
- Whether `VICTORY_LOCKSTEP_WAVES=1` translates `eee76bf6` and its kin, and what the ray-traced passes then cost.
- Exactly how Metal's serial compute encoder schedules back-to-back independent dispatches on Apple GPUs (general knowledge says serialised; needs measuring).
