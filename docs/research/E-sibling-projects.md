# E. Sibling projects: what VIctory's forks and rivals have already solved

Research date: 27 November 2026. Everything here was read from GitHub (`gh`, shallow clones in the scratch `ext/` folder, no code run) and from the public tracker portwatch-vi.xyz (its `data/tracker.json`, updated 2026-11-27T22:08Z). No game data was opened.

Marks used: **[inferred]** means my reading or conclusion, not a claim the project makes. **[unverified]** means a project's own claim that nobody else has checked, as far as I can tell. Repo paths are `owner/repo:path@commit` for the commits I read:

| Repo | Commit read |
|---|---|
| Marvisak/VIctory | `63bcca43` (2026-11-26) |
| trustno1-coder/VIctory-NVIDIA | `df2daafe` (2026-11-27) |
| fxceless/victory-fork | `2eade68c` (2026-11-27) |
| DoubleGhosty/cool_fox | `42b95b99` (2026-11-27) |
| ZigZagBoi1/ScarlettPort | `a02e7d44` (2026-11-27) |
| ivall/xcl (mirrors xcl-dev/xcl) | `2c717a04` (2026-11-27) |
| stellarr-studio/kelvaroq | `92606ea7` (2026-11-27) |
| DexNom/VIctory | `4ad86927` (2026-11-27) |
| halfwave50/VIctory-macOS-halfwave50 (`main-mac`) | `38a6dffb` (2026-11-27) |
| 64bitMango/VIctory-macOS | `f10fdbd6` (2026-11-27) |
| pragyaangaur/VIctory-macOS | `d1609d9d` (2026-11-27) |
| j1503/Mangrove (`dev`, a Native-Victory-macOS fork) | `ed74218b` (2026-11-27) |
| ZSlayerHQ/victory-world | `91b7bd66` (2026-11-26) |

---

## 1. Which projects exist

### Found

| Name you gave | What it is | Link |
|---|---|---|
| Upstream | Marvisak/VIctory, GPL-3.0-or-later, 13.8k stars, 2.4k forks | https://github.com/Marvisak/VIctory |
| "Victory-NVIDIA" | **trustno1-coder/VIctory-NVIDIA**, GPL-3.0-or-later, 2.8k stars, about 960 forks. Since 2026-11-26 its tree is readmet3xt-lab/foxhound (`02fc18a`), with its own additions on top. It is now the base for most of the Windows scene | https://github.com/trustno1-coder/VIctory-NVIDIA, https://github.com/readmet3xt-lab/foxhound |
| "victory-fork" | **fxceless/victory-fork** (hyphennn's line), 3.4k stars. On 27 Nov it **dropped its own line and rebased onto VIctory-NVIDIA `959dcaf`** (its README, top section). Its older work is kept in history up to `9a9091d1` | https://github.com/fxceless/victory-fork |
| "cool_fox" | Originally **codec-d/cool_fox** (CGBJ). That repository is gone: `gh` cannot resolve it, and PortWatch says the code "was public briefly and is offline now". The live continuation is **DoubleGhosty/cool_fox** (851 stars). Its `docs/replay.md` holds `VICTORY_RECORD`, `VICTORY_ASYNC_SUBMIT` and `VICTORY_JOIN_PARTS`. The same switches and doc are in VIctory-NVIDIA, fxceless and clankenjoyer/scarlet-fps | https://github.com/DoubleGhosty/cool_fox |
| ScarlettPort | ZigZagBoi1/ScarlettPort, 1.3k stars. Engine under GPL-3.0-or-later (`engine/`), shipped beside a copy of XCL (`runtime/xcl/`). Its issue/PR 64 is the "levels on demand" fix | https://github.com/ZigZagBoi1/ScarlettPort, https://github.com/ZigZagBoi1/ScarlettPort/pull/64 |
| Wine macOS route | pragyaangaur/VIctory-macOS (293 stars), with forks halfwave50/VIctory-macOS-halfwave50 ("Halfwave") and 64bitMango/VIctory-macOS | https://github.com/pragyaangaur/VIctory-macOS |
| Native macOS | LakshanSivakumar/Native-Victory-macOS, 125 stars, 54 forks | — |

Other projects that matter, found on the way:
- **XCL** (ivall/xcl, alias xcl-dev/xcl), 8.7k stars, GPL-3.0-or-later (`Cargo.toml`). It is an independent layer, not a VIctory fork, and it translates RDNA2 to HLSL and then DXIL. It has the clearest wave64-on-wave32 design (§3.5) and true zero-copy title memory on Windows.
- **Kelvaroq** (stellarr-studio/kelvaroq), GPL-3.0. Built on VIctory and victory-fork. PortWatch ranks it #1 of 45. Its new "unified memory layer" is **not public yet**.
- **DexNom/VIctory** (AMD, ray tracing), Peppacodes/playablegames-peppa (23.5 fps on an RTX 5080), Bebrik229/VIctory-NVIDIA-Hybrid, clankenjoyer/scarlet-fps, skornuta/victory-memory-stack (a patch series that takes VRAM from 12.6 to 8.55 GB), ZSlayerHQ/victory-world (a run harness).

### Not found, or removed
- **avatarmanz/VIctory-7900XTX** and **Belobug/VIctory-Belobug-AMD**: both return 404. PortWatch says GitHub removed both accounts on 27 Nov for a Terms of Service violation. Their work lives on as ported commits inside cool_fox, foxhound and VIctory-NVIDIA, which name the source hash in their comments. AvatarManz was the source of the threaded list recording, the submission line, write guards, the relay and frame record/replay. Belobug was the source of the "renderer ports", the store-site descriptor reports and the texture upload order.
- **codec-d/cool_fox**: gone (see above).
- **Op-lite/victory-scarlett**: 404. Yaekai/victory-scarlett-3070 and scarlet-fps carry it.
- **Leonida** (ItsNotRexed): taken offline on 23 Nov (PortWatch).

### Forks of the native macOS port that are ahead of it
I compared each of the 54 forks with `main` (`gh api compare`). Only three are more than 5 commits ahead:
- **j1503/Mangrove** `dev`: 387 ahead, 455 behind. It has a **Metal frame recorder and replayer** (`crates/victory-gpu/src/native/record.rs`, `replay.rs`; commits `96e1274139`, `48e939af2c`). The local tree has neither file. Its README still says about 0.5 fps on an M5 Pro.
- **sys-skye** `world`: 45 ahead. Native/main merges, rectangle lists, view addresses. Its README says about 1 fps in the world.
- **64bitMango**: 15 ahead, but it is a Wine-route repository.

The most-starred forks of Marvisak/VIctory are fxceless/victory-fork (3.4k), VIctory-NVIDIA (2.8k), ivall/xcl (8.7k, not a fork), DexNom (1.4k) and ScarlettPort (1.3k). New NVIDIA forks appear hourly (`gh search repos victory-nvidia` returns dozens), and almost all of them recombine VIctory-NVIDIA, cool_fox and fxceless.

---

## 2. State of each: how far, how fast, on what

The best frame rates anyone reports are all on Windows NVIDIA, they are self-reported, and most come from indoor opening scenes, not the open world.

| Project | Furthest point | Frame rate, hardware, resolution | Picture | Source |
|---|---|---|---|---|
| Marvisak/VIctory | Prologue reached, graphics shown | **about 1 fps** in the world, RX 6700 XT | No ray tracing; some draws dropped | README "Status (2026-11-25)" |
| **VIctory-NVIDIA** | Plays (no crashes in the measured runs) | **26-30 fps rendered** in the opening rooms (33-38 ms), RTX 5070 12 GB + 9800X3D. Series X profile at **2560x1440 output, DLSS Quality** (internal about 1707x960 **[inferred from DLSS Quality = 2/3]**). Frame generation up to 6x on top. PortWatch verified "20 fps without frame generation". fxceless measured **about 17 fps average in the open world**, RTX 4070, 2560x1440, over 25 minutes | No ray tracing: an "ambient estimate" stands in. The heat-haze pass and the decal defragmentation are left out. Open-water light programs are left out on 32-lane cards by default | VIctory-NVIDIA README "Where it stands"; fxceless README "Why"; tracker.json |
| foxhound (its base) | — | 27-30 fps gameplay, 36-38 ms median in cutscenes, **21 fps on open water** (GPU-bound), RTX 4070 SUPER, 1440p DLSS Quality. "Our CPU work per frame sets it" | As above | VIctory-NVIDIA `docs/README-foxhound.md` |
| fxceless/victory-fork | Now VIctory-NVIDIA plus ray tracing on | With the title's ray tracing: 12.6 fps at 5-7k draws, about 10 fps at 7-12k, RTX 4070, scene at 1080p; about 30 ms of each frame is ray walking | Ray tracing on; some vehicle paint lime green | fxceless README |
| Peppacodes/playablegames-peppa | World, 55-minute session, first missions | **23.5 fps** (42.5 ms median) indoors, RTX 5080 + 5700X3D, **Series S, 720p internal / 1080p output** | Lit, ray tracing off | its README "Where it stands" |
| Bebrik229/VIctory-NVIDIA-Hybrid | — | Claims 32.8 fps median at 1080p Series S with scale 0.5 (so about 540p internal), RTX 5070; 7.9 fps at 2K Series X scale 0.67; 4.7-5.3 fps at 2K native **[unverified]** | — | its README |
| cool_fox (DoubleGhosty) | — | No headline number. RTX 4060 Laptop 8 GB: 2.9 to 11.35 fps after one buffer-placement fix. PortWatch credits the earlier CGBJ private build with 25 fps | — | `docs/buffer-admission-performance.md` |
| Kelvaroq | Prologue and first mission | 7.6 fps (108.5 ms median), RTX 5080. An outside session averaged 10 fps at 1440p on an RTX 4090. Claims 22 ms of GPU work per open-world frame with data in video memory, against about 140 ms in the copy loop **[unverified, layer not public]** | Native DXR ray tracing | its README and `RELEASE_NOTES.md` |
| ScarlettPort | World, control | 7-8 fps, RTX 3060 (Series S). 18.9 → 22.0 fps on an RX 9060 XT after PR #64 | Full picture, ray tracing off | README; PR #64 |
| DexNom | Missions, with ray tracing | 3-4 fps (about 1 fps with ray tracing), RX 7900 XTX | Best-rated picture on PortWatch | tracker.json; `BENCHMARK.md` |
| XCL | Into the 3D world (NVIDIA branch PR #2057) | **About 5 fps** in the world on an RTX 5090 | Incomplete: mesh pipelines refused | ivall/xcl README "Games" |
| ZSlayerHQ runtime | Open world | 216 ms (4.6 fps), RTX 5090, Series X | Parts wrong | ZSlayerHQ/victory-world README |
| **Halfwave (Mac, Wine + D3DMetal)** | Player control, saves, boat | **3.1-3.4 fps** in the prison cell, **2.0 fps driving the boat** at 1080p, 4.8-4.9 fps in the boat cutscene; M4 Pro 48 GB, Series X. Metal HUD: GPU busy only 75-100 ms of a 500 ms frame | Sun, shadows and reflections right; one ray-tracing pass left out | its README "Speed", "Tested on" |
| 64bitMango (Mac, Wine) | — | About 201-209 ms (4.8-5 fps) on an M5 Pro, Series S with the PC upscaler | — | Halfwave's "Mac efforts" table; its README |
| pragyaangaur (Mac, Wine) | World on testers' Macs | 0.4-3.4 s a frame (M1 Max), 2.4-2.9 s (M5 Pro) earlier. A tester's M4 Pro run went from 2.2 to 3.0 fps | Mostly black on M1 Max: 115 wave64 compute shaders refused | its README table |
| Native-Victory-macOS (local) | Prologue world | 1.1-1.3 fps (M-series, warm cache) | Stripes, black blocks | `docs/ROADMAP.md` |

**The best open-world figure is VIctory-NVIDIA's about 17 fps at 1440p (RTX 4070, fxceless's session); the best indoor figures are 26-30 fps (RTX 5070 and RTX 4070 SUPER, 1440p DLSS Quality).** Nobody reports more than 30 rendered fps in the world, because the title paces itself at 30 (see §3.8). No Mac build passes 5 fps.

---

## 3. How each handles the known costs

### 3.0 The framing everyone converged on
VIctory-NVIDIA `docs/findings.md` (from avatarmanz's RX 7900 XTX work) lists four kinds of large cost: noticing title writes, noticing shader writes, moving data, and waiting for a safe order. Gains came from making each one narrower, wider or later. On the 7900 XTX the frame went 280 → 124 → 103 → 75 → 46-65 ms. At 55 ms on the water, the **thread that prepares submissions took 48 ms (the wall)** and the card about 41 ms. Kelvaroq says two thirds of the remaining overhead is the CPU/GPU memory copy loop.

**[inferred]** On Apple Silicon, the copy and moving half of that list (shadow copies, card compares, copy-back of shader writes, upload of buffers) is mostly gone already: the local port wraps pool memory with `newBufferWithBytesNoCopy` (`crates/victory-metal/src/metal.rs:518`; `docs/native-host.md` line 251). That is what XCL does on Windows with `OpenExistingHeapFromAddress` (`ivall/xcl:crates/xcl/src/gpu/uma.rs`), and what Kelvaroq is building. So the Windows forks' biggest wins (card compares 11 → 22 fps, `VICTORY_CARD_BUFFERS`, `RELAY`, `LAND`, `PORT_CONSTANTS`) **do not transfer as such**. Their descriptor, texture, submission and wave work does.

### 3.1 Descriptor heaps the title writes with plain stores
- **Upstream and VIctory-NVIDIA do mirror; Windows does not avoid it.** Heap handles are plain addresses, records are 32 bytes (RDNA2 T#/V# size), and the host heap keeps the title's slot order (`VIctory-NVIDIA:crates/victory-gpu/src/descriptor.rs` header; `descriptor/host.rs` header). Changed slots are found with the write watch, by page, and mirrored. On the 7900 XTX that was "400,000 slots looked at, 40,000 mirrored a frame, most of them empty" (findings.md).
- What made it cheaper on Windows:
  1. *Leave records to the draws*: only slots a draw reads through a table it binds are made at draw time. This cut the frame from **280 to about 124 ms**, the biggest single gain in findings.md.
  2. *Per-slot-range locks instead of one heap lock* (`descriptor/host.rs`, "a lock for every few hundredth of the slots"; profile thin-2).
  3. `VICTORY_SYNC_IN_PLACE`: compare records in place, no copy first. From Belobug `15ab94e`; 7.4 + 5.3 ms of thread time saved there, 2.6-3.1 ms here.
  4. `VICTORY_SPANS_QUICK`: a lock-free check of whether a slot is in a span. From Belobug `a284ca7`; 4 of 16 ms of waiting.
  5. `VICTORY_HEAP_SYNC_AT_SUBMIT` (`heap_marks.rs`): rounds start at the submit call.
- **Store-site reports: the direct answer to the local issue #43.** The title fills draw and dispatch tables with **six 32-byte `vmovups` stores in two functions** (graphics and compute, three loops each). Its other records arrive through its `memcpy`/`memmove` imports. avatarmanz's "renderer port 2" (`9997d255`, `4cb90bee`) patches those six stores, after checking their bytes, to jump to a stub. The stub does the store, then sets a byte per slot and a byte per 128-slot chunk in host maps. There is no call, no lock and no fault. The memcpy/memmove wrappers mark the slots they copy, and a write-watch fallback every N frames catches writers the patch misses. Two Mac Wine forks carry clean rewrites:
  - `halfwave50/VIctory-macOS-halfwave50:crates/victory-loader/src/descriptor_sites.rs` and `crates/victory-gpu/src/descriptor/reports.rs` (`VICTORY_HEAP_REPORTS=check|1`; commit `679329d48b`). The `check` mode verifies that the reports match the page scan before you trust them.
  - `64bitMango/VIctory-macOS:crates/victory-loader/src/mark_stores.rs` and `crates/victory-gpu/src/write_marks.rs` (`VICTORY_WRITE_MARKS=1`; commit `41b5b3f2cd`). It cut about 434,000 record compares a frame (about 4.9 ms plus 0.6 ms of watch queries). It includes the fallback fix from Belobug PR #354.
  - **Policy note [inferred]:** these files embed title RVAs and byte patterns of title code. The local repo's policy bans disassembly listings, so check whether short byte-check patterns are allowed before porting.
- **Bigger-heap problems**: NVIDIA caps shader-visible heaps at 1M descriptors. Bebrik229 adds a 2^21-entry virtual-to-physical slot remap table bound as a root SRV, plus three heap banks (`crates/victory-gpu/src/descriptor/host.rs`, `VICTORY_SLOT_REMAP`) **[unverified]**. Metal argument buffers have no such cap **[inferred]**, so this is not needed here.
- **No mirroring at all (XCL, Kelvaroq)**: XCL keeps console descriptors in UMA. Shaders read **raw V# buffer records** and resolve their address in title memory. Only T# word 0 (and S# word 3) is renumbered to a PC heap index when records are copied (`ivall/xcl:HANDOFF.md` "Console descriptor heaps – finished"; `console_heap.rs`). Kelvaroq says "translating each descriptor once, when the game writes it" brought heavy-frame bookkeeping from about 18 s to about 60 ms on recorded data, with a 5 ms target **[unverified]**.

### 3.2 Texture streaming and tiled console textures
- Upstream: textures are made when a shader first reads them; console tiling is detiled on the CPU for the modes the title uses (`Marvisak/VIctory` README).
- VIctory-NVIDIA (`crates/victory-gpu/src/texture.rs`, `resource.rs`, `tiles.rs`, `texture/ahead.rs`):
  - `VICTORY_TEXTURE_SAME`: before detiling again, check whether the host copy already holds the bytes title memory holds now. "Of 787 repeated uploads of a frame that streams, 398 were equal in every byte."
  - `VICTORY_LAZY_TEXTURES` (on): host copies made on first use.
  - `VICTORY_PRELUDE_UPLOADS` (Belobug `5d6bd84`): uploads decided at submission, in the submission that samples them; this fixed flicker.
  - `VICTORY_UPLOAD_AHEAD`: speculative uploads before the title asks.
  - A dedicated copy queue.
  - **`VICTORY_LEVELS_ON_DEMAND`**: textures become reserved (tiled) resources, and memory is given only to mip levels whose title memory is mapped. Uses `UpdateTileMappings` (`tiles.rs`).
- **ScarlettPort PR #64**: levels on demand had never taken effect, because the texture pool path ran before the `reserved` check. After the one-line fix, 4,049 of 5,172 MB of host copies turned out to be unmapped levels. Median 53.0 → 45.4 ms (18.9 → 22.0 fps), p90 92-160 → 75 ms, texture passes refused for lack of room 2,839 → 48 (RX 9060 XT). https://github.com/ZigZagBoi1/ScarlettPort/pull/64
- fxceless: a pool gate that keeps the card under its budget (`pool.rs`, `VICTORY_POOL_GATE`), which removed 90 → 160 ms drift in long sessions. miaohaixiang1-netizen/cool-fox-12gb: `VICTORY_TEXTURE_DROP_MIPS` (the local port has the same idea as `VICTORY_TEXTURE_DROP_TOP_MIP`).
- XCL: a full GFX10 mip-chain and tail model (`tiling::Chain`, after addrlib `Gfx10Lib`), all 14 2D swizzle modes plus 6 thick 3D modes, verified bit-exact on 908/912 retail textures (`HANDOFF.md` "Tiled textures from console memory"). Detiling is on the CPU there too.
- **Nobody detiles on the GPU.** I found no compute detiler in any tree. All `detile` hits are CPU paths in `draw.rs` and `host.rs`.

### 3.3 Command submission
- **`VICTORY_THIN`** (`VIctory-NVIDIA:crates/victory-gpu/src/list/thin.rs`, from avatarmanz). The title makes 45-60k list calls a frame, and translating each one inside the call cost 3.5 µs, or 160-190 ms of CPU a frame on five title threads. With THIN, each call only appends its arguments, plus copies of what they point at, to a word stream. **N worker threads (default 8, `VICTORY_THIN_THREADS`; cool_fox uses a third of the logical CPUs) translate streams in 1,024-word chunks while the title is still recording**, several lists at a time. The comment explains why deferring is legal: the console's GPU also reads heaps and constants only when the list runs. Measured 75 → 68 ms on the 7900 XTX.
- **`VICTORY_ASYNC_SUBMIT`** (`queue/behind.rs`; idea from fxceless `f85101b6`). One "line" thread prepares and submits in the title's order, across all queues, presents included. Fences and bottom-of-pipe writes are signalled only when the GPU has really run the work. The line is bounded in frames and in submissions. Profile that motivated it: the render thread spent 202 of 292 ms inside submit.
- **`VICTORY_JOIN_PARTS`** (`host.rs` around line 3221): several submissions joined into one host call; 0.6-3 ms shorter frames. "Submissions joined, card steps, textures sent ahead": 68 → about 63 ms.
- Peppacodes PR 20, "the title's submissions merged": 46.0 → 42.5 ms median.
- Caveat: cool_fox ships `VICTORY_THIN=0` and `JOIN_PARTS=0` by default on NVIDIA, citing video-frame sync and head skin not drawing.
- XCL: non-blocking pipeline creation (a stand-in pipeline at once, the real one built in the background); one host list per title list.
- **[inferred]** None of these has been ported to Metal. The local port's one-thread, under-a-lock encoder is the upstream design that THIN and ASYNC_SUBMIT replaced. On Metal the equivalent is parallel encoding into several command buffers (or Metal 4 `MTL4CommandBuffer` with one `MTL4CommandAllocator` per thread), committed in order from a single line thread.

### 3.4 Pipeline and shader caches
- Upstream: `translate --cache --pipelines` translates every shader (about 1.3 GB) and pre-builds every pipeline in the title's own shader pack (about 27,000) into the host pipeline library ahead of time.
- foxhound and VIctory-NVIDIA: `VICTORY_PIPELINE_BOOK=1` writes down every pipeline a run makes, and `victory warm` makes them all ahead. The NVIDIA driver caches per program path. The first run of a new build restarts itself after about 20 s for this reason.
- cool_fox: `VICTORY_PIPELINE_WAIT_MS=0` and `VICTORY_LIBRARY_STORE_LATER=1` remove 500 ms waits and 200 ms library-save hitches.
- ScarlettPort: `scarlett pipeline-cache --seed/--fill` reads the title's own precompiled pipeline list (PRs #223, #249-#254). A pipeline that crashes the driver is retried alone (#104, #146).
- fxceless: ray-tracing resolve pipelines are no longer waited on; before that a frame took about 280 ms while any of them compiled.
- findings.md: from 270 to 660 s of a session had frames over 200 ms, almost all while new pipelines were being made.

### 3.5 64-lane console waves on 32-lane GPUs (NVIDIA and Intel share the problem)
- **Upstream lineage (VIctory-NVIDIA, the local port)**: per-program choice of forms, in `crates/victory-shader/src/emit/mod.rs` (around line 520-670) and `lower.rs`:
  - "local waves" (each host wave on its own, exact for the allocation idiom; `VICTORY_WAVE_LOCAL`);
  - exact forms that use group barriers;
  - an approximate half-wave form as the last resort;
  - `VICTORY_WAVE_WIDE` (barriers inside branches), **off because it lost the device** (`ptfx_CS_lightAtlas_*`);
  - `VICTORY_GROUP_SYNC`;
  - whole-wave sections simulated symbolically (`wave.rs`).
  - **Thread tickets** (`VICTORY_THREAD_TICKET`, on): console threads in groups of several host waves take their index from a groupshared counter, because NVIDIA forms waves from non-consecutive threads in 3-D groups. Commit `854f57f`, a port of Vice-Tay `c125c0c`. ScarlettPort ported it too (#304).
  - Water: fxceless `emit/water_tile_slots.rs` (idea from xss3009) fixes the second host wave overwriting the first wave's tile slots. VIctory-NVIDIA by default leaves out two water-light programs on 32-lane cards (`VICTORY_WATER_LIGHT=1` runs them), which took 25 → 30 fps on the first boat ride.
  - foxhound translates with `VICTORY_HOST_WAVE=32` set on NVIDIA.
- **XCL: the cleanest design** (`ivall/xcl:docs/wave64-on-wave32.md`, GPL-3.0-or-later). One console wave64 runs as two hardware wave32 "halves" of the same group, with console threads assigned by a groupshared counter. The halves exchange only where a value must be whole-wave:
  - each mask written by `v_cmp*` (two 32-bit ballots become one 64-bit mask);
  - `v_readlane` / `v_readfirstlane` (the owning half wins);
  - `ds_bpermute` (32 words);
  - GLC scalar loads (half 0's value).

  DPP, `ds_swizzle` and `permlane16` stay inside a half, as the ISA already does. So both halves keep identical SGPRs and branch identically.
  - Synchronisation: a group barrier when a group is one console wave. When a group holds several console waves, double-buffered groupshared arrival counters with a bounded spin that degrades instead of hanging.
  - A backward liveness pass keeps masks that are only read lane by lane (selects, carries) local, so they need no exchange.
  - Cost on an RTX 3090: 1.04-1.11x with no exchange left, 1.74-1.81x with one readfirstlane per loop, up to 4.1-4.3x for the counter form.
  - Wave64 VS/PS cannot be paired, so a forward data-flow pass resolves reads of lanes ≥ 32 to constants, reduction identities or SGPR spill-slot shadows. Every such read in the pack resolves (1,082 constants, 355 unwritten, 3,740 slot reads).
  - Measured on the title's pack: 613 programs change.
- halfwave50: `VICTORY_HALVES_WHOLE_WAVE=1` for the ray-sorting programs (blocks on water) is "not all fixed yet".

### 3.6 Reads of title memory from shaders
- Upstream: "title memory read by address", plus a page directory for ray walkers. DexNom: the translator had marked every mapped window as writable; tracking writes separately took 3.47 s → 0.97 s per frame and the compared memory from 12.8 GB to 2.7 GB (`BENCHMARK.md`). fxceless: `VICTORY_MEMORY_NEAR` reuses a page lookup for later loads of the same turn (one lookup instead of nine on instance entry).
- XCL: up to four 4 GiB UMA windows, chosen by address bits `(addr>>32)&3`; every access site picks its window (`HANDOFF.md` "Title memory above 4 GB").
- The local port already reads through a page table (`ROADMAP.md`), so this is the same family.

### 3.7 GPU memory management
- On Windows this is about VRAM budgets:
  - card-buffer admission with a large-buffer reserve (cool_fox `docs/buffer-admission-performance.md`: an upscaler scratch buffer in system memory cost 63 ms a dispatch, and 2.9 → 11.35 fps on an 8 GB card);
  - fxceless's pool gate;
  - frame generation's reserve;
  - skornuta/victory-memory-stack.
- **[inferred]** On a 256 GB M5 Ultra these limits are mostly moot. What still matters is the *count* of host texture copies and whether they are needed (levels on demand, `TEXTURE_SAME`).

### 3.8 Frame pacing and the 30 fps ceiling
- **The title limits itself to 30 fps.** `VIctory-NVIDIA:crates/victory-loader/src/frame_rate.rs` documents the mechanism. The title reads its frame-rate setting at two sites, which are patched to an immediate value after a byte check. The simulation step is at least 1/rate and at most 1/15 s, so game time stays correct. `crates/victory-gpu/src/frame.rs` is the matching host frame clock, and `VICTORY_FRAME_INTERVAL_MS` is the switch (cool_fox: 16.667 or 8.333 ms).
- **Without this patch, >30 fps rendered is impossible on any host [inferred from that comment].** foxhound: "the layer itself costs about 33 ms a frame today, so it stays near 30".
- Presents: bounded in frames by the ASYNC_SUBMIT line. Kelvaroq: "async present", up to 2 frames ahead (claim).

### 3.9 Upscalers and frame generation
- foxhound and VIctory-NVIDIA (`docs/dlss.md`, `crates/victory-gpu/src/streamline.rs`) **interpose the title's FidelityFX loader imports**. Only an upscale `ffxDispatch` (type 0x10001) is taken, and it is fed to DLSS with the same colour, depth, motion vectors, exposure and reactive mask, at the same place in the list. Everything else goes to the title's own DLL.
- Frame generation runs at the present, using the last upscale's depth and motion vectors and a HUD-less colour copy; it needs the submission line. FSR 3 frame generation is the fallback.
- `VICTORY_NATIVE_1440P` patches the image so that Series X renders and outputs 2560x1440.
- Upstream offers the PC FidelityFX DLL (`VICTORY_FIDELITYFX_DIR`). XCL runs the console FSR 4 on PC GPUs.
- **[inferred]** The same interposition point maps onto MetalFX `MTLFXTemporalScaler` (and Metal 4's frame interpolator) on a Mac.

### 3.10 Unusual architecture
- XCL: HLSL as the intermediate form; console compute lists replayed in console format; translated pipelines get a stand-in while they build.
- Kelvaroq: game memory placed in VRAM behind the card's page tables, with only CPU-touched pages moving; mesh draws through the amplification stage to drop the indirect clamp pass (claims).
- ScarlettPort: two runtimes side by side (its engine and XCL).
- The local port's arm64 recompilation of the whole executable (#115) is unique to it.

---

## 4. Tools worth having

| Tool | What it does | Where | Portable to Metal? |
|---|---|---|---|
| **Frame recorder and replayer** (`VICTORY_RECORD`, `victory replay`) | Captures one frame's host D3D12 work plus the memory it reads, and replays it without the title. Gives per-submission and per-command GPU times (`--timing detailed`), A/B experiments (`--compare --skip-hash-passes`, `--batch-clamps`, `--buffers vram/sysmem`, `--no-barriers`, `--merge-barriers`, `--skip-shader`, `--shaders <dir>` to swap in retranslated DXIL), `--pixel x,y` (which command wrote this texel), `--diverge` (nondeterminism), `--images` | VIctory-NVIDIA `crates/victory-gpu/src/replay/` (`record.rs` 2.8k lines, `play.rs` 3.5k), `docs/replay.md`, tests `tests/replay.rs` | D3D12-specific. **A Metal port already exists: j1503/Mangrove `crates/victory-gpu/src/native/record.rs` and `replay.rs`** (`dev`, `96e1274139`), which records at the native host's `Title::pump` level and replays through the current translator, comparing colour targets. That is the right level for this port. Captures contain game memory: keep them outside the repo |
| In-session A/B (`crate::ab`) | Flips switches while the title runs | VIctory-NVIDIA `crates/victory-gpu/src/ab.rs` | Plain Rust; easy |
| Frame line and timeline (`VICTORY_TIMELINE`), F3 panel (`VICTORY_PANEL`, `host/panel.rs`) | Per-frame split: preparing thread, card busy, waits, copies | VIctory-NVIDIA `timeline.rs`, `host/panel.rs`, `host/menu.rs` | Logic portable; the overlay needs Metal drawing |
| `VICTORY_GPU_TIMING` | Each list run and timed alone (disables pipelining) | upstream README | Use Metal counter sample buffers instead |
| ScarlettPort `SCARLETT_GPU_PROFILE` | Card time by pipeline | `engine/crates/scarlett-gpu/src/gpuprof.rs`, `frametl.rs` | Idea portable (Metal timestamps per encoder) |
| Memory map (`VICTORY_MEMORY_MAP`) | Private memory by owner | cool_fox `docs/profiling.md` | Portable |
| Run harness | Starts runs, records the screen, summarises and compares runs, PresentMon and RenderDoc hooks, shader ratchet | ZSlayerHQ/victory-world `harness/*.mjs` (Node, with tests) | Mostly portable (Node). Swap PresentMon/RenderDoc for Metal HUD and Instruments `xctrace`. The local `tools/macos/run-summary.sh --compare` already covers part of it |
| XCL GPU instruction tests and the `bench_split_wave64` timing benchmark | Per-instruction translated-shader tests on a GPU; GPU-timestamp benchmark of the wave64 split forms | ivall/xcl `crates/xcl/src/gpu/recomp/runner.rs`, `tests/` | Method portable; code is HLSL/D3D12 |
| ScarlettPort's ranked experiment plan | One switch at a time, ≥3 repeats, median and p95, never time with GPU-timing on | `docs/PERFORMANCE_FINDINGS.md` §6 | Method |
| Halfwave's "Tested on" table | Per-Mac fps table with build hashes | halfwave50 README | Method |

---

## 5. What to borrow, ranked (for a Metal host on an M5 Ultra)

All the sources below are GPL-3.0-or-later (VIctory lineage, XCL `Cargo.toml`) unless noted, so they are compatible with this repo's GPL-3.0.

1. **Threaded list recording plus an ordered submission line** (`VICTORY_THIN` and `VICTORY_ASYNC_SUBMIT`).
   - Source: VIctory-NVIDIA `crates/victory-gpu/src/list/thin.rs` (from avatarmanz) and `crates/victory-gpu/src/queue/behind.rs` (from fxceless `f85101b6`); plus `JOIN_PARTS` in `host.rs`.
   - Why: it is the only measured fix for "8,200 dispatches and 4,300 draws encoded on one thread under a lock", and 36 CPU cores make it pay more here than on an 8-core PC.
   - Adaptation: **high.** Take the design and the legality argument (heaps and constants are read when the list runs, not when it is recorded). Rewrite the D3D12 calls as parallel `MTL4CommandBuffer` / allocator encoders committed in order. The fence-paying rules port directly.
2. **Store-site descriptor reports instead of remirroring** (local issue #43).
   - Source: halfwave50 `crates/victory-loader/src/descriptor_sites.rs` plus `crates/victory-gpu/src/descriptor/reports.rs` (`679329d48b`), or 64bitMango `crates/victory-loader/src/mark_stores.rs` plus `crates/victory-gpu/src/write_marks.rs` (`41b5b3f2cd`). Both rewrite avatarmanz "renderer port 2" `9997d255`/`4cb90bee`.
   - Adaptation: **low to medium.** They are already Rosetta-hosted Mac code. The stubs need to call into this port's descriptor path instead of `sync_heaps`. Keep the `check` mode and the write-watch fallback, and clear the byte patterns with `cargo xtask policy` first.
   - Combine it with "leave records to the draws" (VIctory-NVIDIA `descriptor.rs`), the 280 → 124 ms win.
   - **Longer term [inferred]:** follow XCL and Kelvaroq and translate a record once, when it is written. Let shaders read raw V# from unified memory, and keep only T#/S# slots translated to Metal resource IDs.
3. **Wave64 as two exchanged wave32 halves.**
   - Source: XCL `docs/wave64-on-wave32.md` and `crates/xcl/src/gpu/recomp/emit.rs`, `x64_masks.rs` (liveness pass), `upper_lanes.rs` (VS/PS lanes ≥ 32).
   - Smaller pieces: VIctory-NVIDIA thread tickets (`854f57f`, `emit/lower.rs` `ticket_on`) and fxceless `emit/water_tile_slots.rs`.
   - Why: it fixes the refusals and the approximate half-wave results that leave water and ray lists broken on Apple GPUs.
   - Adaptation: **high.** XCL emits HLSL and this port uses its own GFX10-to-DXIL emitter, so port the *protocol* (which operations exchange, double-buffered counters, bounded spin, mask liveness), not the code. Apple has no forward-progress guarantee spelled out for spinning waves **[inferred risk]**, so prefer the barrier form for single-wave groups.
4. **Lift the title's 30 fps limiter.**
   - Source: VIctory-NVIDIA `crates/victory-loader/src/frame_rate.rs` and `crates/victory-gpu/src/frame.rs` (`VICTORY_FRAME_INTERVAL_MS`).
   - Why: the goal is impossible without it.
   - Adaptation: **low.** It is a byte-checked image patch plus a host frame clock; check the policy on embedded patterns.
5. **Texture streaming: skip identical re-uploads, and levels on demand.**
   - Source: VIctory-NVIDIA `texture.rs` (`VICTORY_TEXTURE_SAME`: half of repeated uploads were identical), `VICTORY_PRELUDE_UPLOADS` (Belobug `5d6bd84`), `tiles.rs` (`VICTORY_LEVELS_ON_DEMAND`), and the ScarlettPort #64 fix (one condition, 18.9 → 22.0 fps).
   - Adaptation: **medium.** On Metal use sparse textures (`MTLHeap` of type sparse plus `MTLResourceStateCommandEncoder`/`updateMappings`), or, with 256 GB, simply hash-gate the uploads.
   - Pair it with a **GPU compute detiler** reading from the no-copy buffer. No sibling has one, so this is new work and unproven **[inferred]**.
6. **Frame recorder and replayer for Metal.** Source: j1503/Mangrove `crates/victory-gpu/src/native/record.rs` and `replay.rs` (GPL-3.0). It is the same codebase lineage, so adaptation is **low**: rebase it onto main. Its experiment switches should copy VIctory-NVIDIA `docs/replay.md` (`--timing detailed`, `--compare`, `--pixel`).
7. **Pipeline book and `warm`**, with non-blocking pipelines. Source: foxhound's `VICTORY_PIPELINE_BOOK` and `victory warm`, cool_fox `VICTORY_PIPELINE_WAIT_MS=0`, XCL's stand-in pipeline. Adaptation: **low to medium.** Map it onto `MTLBinaryArchive` / Metal 4 pipeline archives, which are per OS and GPU.
8. **Upscaler interposition.** Source: VIctory-NVIDIA `crates/victory-hle/src/modules/fidelityfx` (the `Interpose` around `ffxDispatch` 0x10001) and `streamline.rs`. Swap Streamline for MetalFX temporal scaling (and frame interpolation). Adaptation: **medium.** Lets Series X render below 4K.
9. **Smaller items:**
   - Belobug's lock-free spans and in-place sync (`descriptor/host.rs`, `descriptor.rs`);
   - DexNom's separate write tracking for ray walkers;
   - fxceless's `VICTORY_MEMORY_NEAR` for page lookups;
   - VIctory-NVIDIA's `VICTORY_LEAVE_OUT` list of passes that are safe to skip without ray tracing (heat haze, and the decal defragmentation at 5.6 ms of GPU).

### Tried and dropped (and why)
- From VIctory-NVIDIA `docs/findings.md` "Measured and not worth it" (7900 XTX):
  - unordered early pipelines (AMD's compiler crashed);
  - a second drawing queue;
  - mapping pages on 16 threads (longer frames);
  - 4-dword scalar loads;
  - wave-size, FMA and fast-reciprocal tweaks, leaving out barriers (under 0.1 ms each);
  - exact RDNA float rules (0.8 ms);
  - **running console shader code natively on the card**: no raw ISA path in the driver, the GPU generations differ, and the estimated gain was under 1 ms;
  - the on-screen panel by default (it costs).
- `VICTORY_WAVE_WIDE`: barriers inside branches lost the device (`emit/mod.rs` comment). XCL PR #33's first rendezvous, with single slots and timeouts into stale data, hung the GPU in the FSR 4 pass (`docs/wave64-on-wave32.md` "Relation to earlier work").
- `VICTORY_PORT_CONSTANTS` (the constants heap read in place) was slower on a 12 GB card, and `PORT_CBV` dropped surfaces on 8 GB NVIDIA, so both are opt-in (foxhound README, cool_fox README). **[inferred]** UMA removes the reason both failed; worth retrying on Metal.
- `THIN` and `JOIN_PARTS` are off by default in cool_fox's NVIDIA launcher (video-frame sync, head skin).
- `GPU_TIMING` disables pipelining, so it must not be used for fps comparisons (ScarlettPort PERFORMANCE_FINDINGS §4, cool_fox buffer-admission doc).
- fxceless abandoned its whole line for VIctory-NVIDIA (about 10 vs 17 fps).
- Kelvaroq says earlier public attempts to remove the copy loop failed, and that the cause was not the game **[unverified; layer unpublished]**.
- Halfwave measured the GPU busy only 75-100 ms of a 500 ms frame under Wine/D3DMetal. Its waits are between submissions, the same problem THIN and ASYNC_SUBMIT solve on Windows.

---

## 6. Gaps and caveats
- Every frame rate above is self-reported. Only VIctory-NVIDIA (20 fps), AvatarManz (16 fps) and CGBJ (25 fps) are "PortWatch-verified" (tracker.json). Most are indoor opening scenes; the only open-world numbers are fxceless's 17 fps session, foxhound's 21 fps on water and Halfwave's 2 fps driving.
- I did not read the avatarmanz or Belobug originals (removed); I relied on the ports that name their hashes.
- I did not build, run or benchmark anything.
- portwatch-vi.xyz's HTML renders client-side; I read its JSON data file directly.
