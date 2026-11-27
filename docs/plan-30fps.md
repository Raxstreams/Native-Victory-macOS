# Plan of attack: the open world above 30 fps on the M5 Ultra

Draft for review, 27 November 2026. It covers the fork `Raxstreams/Native-Victory-macOS`, branch `integration`. One machine is the target: a Mac Studio with an M5 Ultra (36 CPU cores, 80 GPU cores, 256 GB, macOS 27.0, Metal 4). Nothing else has to work.

The evidence is in seven research reports under [docs/research/](research/) and in the measurements of section 3. A second reviewer then attacked the draft; its findings are folded in and listed in Appendix C. Where a number is an estimate and not a measurement, the text says so.

## 1. Verdict

**The goal is reachable in stages. The first stage is not speed: today the game does not stay up in its world on this Mac for three minutes. The last stage is beyond what anyone has done on any platform.**

- **Today:** about 0.8 fps in the game's world on `integration` and about 1.1 fps on upstream `main`, with roughly 70% of the frame's work running. Both stopped within three minutes of entering the world: `integration` on a GPU hang error, `main` on GPU time-outs with the GPU pinned at 100%. Menus and loading screens already run at the game's own cap of 30 fps.
- **State of the art:** the best Windows forks report 26–30 fps indoors and about 17 fps in the open world, on NVIDIA cards with DLSS. No Mac build passes 5 fps. Nobody reports more than 30 rendered fps in the world.
- **The game caps itself at 30 fps.** Our own log shows it asking for a 33.333 ms frame interval. Going above 30 needs a patch to the game's limiter, which the Windows forks already carry.
- **Why I think 30 is reachable here:** on the CPU side the frame is slow because of how the host does its work, not because the hardware is short. Nearly all of it is host work done on one thread under one lock, and those are design choices we own. This Mac also removes the largest cost the Windows forks still fight (copying between CPU and GPU memory), because memory is shared.
- **What I am least sure of:** the GPU. Nobody has measured what a complete frame costs on an Apple GPU, the figures that exist come from a smaller profile with a third of the work missing, and the translated shaders carry known overheads. The plan therefore measures the GPU in Phase 0, before any large investment, and section 9 says what result would stop the project.

The plan has five phases. Each ends at a measured gate.

| Phase | What it does | Gate (in the game's world, on this Mac, live) |
|---|---|---|
| 0. Foundations | A world run that lasts; a repeatable benchmark; a frame-time breakdown for CPU and GPU; a recorder and replayer; a test gate that runs Metal | Ten minutes in the world without a GPU error; one command prints where a frame's time goes, within ±5% run to run; a first estimate of a complete frame's GPU time |
| 1. Serial CPU cost | Stop re-hashing textures, stop copying textures back on the CPU, stop rebuilding descriptors | Host work under 60 ms a frame; about 5–10 fps (estimate) |
| 2. Concurrency | Take recording and encoding off the one lock; let commands overlap on the GPU | No game thread blocked on a host lock or a full queue for more than 1 ms a frame; about 12–20 fps (estimate) |
| 3. GPU time | Make the translated shaders cheaper; render fewer pixels and upscale | GPU under 25 ms a frame; 30 fps held |
| 4. Past 30 | Lift the game's limiter, pace frames | Above 30 fps rendered |

Two tracks run alongside: **completeness** (making the skipped work run, so the frame rate is honest) and **stability**.

## 2. The goal, made measurable

"More than 30 fps" needs a scene, a resolution and a picture standard, or it cannot be tested. I propose these; section 10 asks you to confirm or change them.

- **Scene A, the prologue's world:** the first world scene after the story loads. Scripted input reaches it today in about 75 seconds with no one at the keyboard, so it is the benchmark from day one.
- **Scene B, free roam:** an outdoor scene with traffic, loaded from a save. This is the one that counts in the end. No save exists yet: one has to be made by playing past the prologue, which is not practical until the game runs at a few frames a second. Until then every gate is measured on Scene A.
- **Measure:** a fixed span of game frames, not of seconds, so a fast build and a slow build are compared on the same content. Three live runs, reporting the median frame rate and the slowest 1% of frames, with shader and pipeline caches warm.
- **Output:** 1920×1080, which is what the connected display shows.
- **Picture:** complete and correct to your eye, with the ray-traced passes left out at first (section 6.5).
- **Rendered frames only.** Frames made by interpolation do not count unless you say they do.
- **Stable:** 30 minutes in the world without a crash, freeze or GPU error.

Every frame-rate figure is reported with **coverage** beside it. Coverage is the share of the game's draws and dispatches that had a pipeline **and** did real work (a dispatch of zero groups or an indirect draw of zero records does not count), together with a named list of the passes still missing. A fast frame that skipped a third of its work is not progress.

## 3. Where we are

### 3.1 Measured on this Mac

Headless, Series X profile (the default above 24 GB), with Apple's shader converter 4.0.3.

| Measurement | Result |
|---|---|
| Boot movie, menus, loading | 30.0 fps, held at the game's own 33.333 ms interval |
| Cold start: translating about 16,400 shaders | 84–92 s cold, 13 s from the disk cache after |
| Reaching the world unattended | about 75 s once setup is saved |
| `integration`: first seconds in the world, cold pipeline cache | 64 frames in 104 s (0.6 fps), with 2,601 pipelines bound for the first time |
| `integration`: world, after the first frames | 0.77 and 0.79 fps over two blocks of 64 frames (about 1.3 s a frame) |
| `integration`: how that run ended | A GPU hang error 2.5 minutes into the world; macOS then ignored the process's GPU work and the picture stopped. The run before it died on its first world frame, when the game's 30-second watchdog fired during 600 pipeline compiles |
| Upstream `main`: world | 64 frames in 56 s (1.1 fps); 51 s later, 20 GPU time-out errors, GPU utilisation at 100% for at least 40 s, no further frames |
| Work per world frame (`integration`) | about 3,400–3,900 draws and dispatches recorded, of which 960–1,100 had no pipeline (about 71% by the simple count; less by the stricter definition of section 2) |
| Copying GPU-written textures back to game memory (`integration`) | 140–160 ms a frame for 47 MB a frame. It became the default with upstream PR 449 |
| Typed buffer views made | 3,700–4,700 a frame |
| Process CPU use in the world | about 3.8 of 36 cores busy |
| GPU utilisation in the world, before the hang | 19% in a single reading |
| Where the CPU time was, two minutes into the world (a 10-second sample, coarse: 81 snapshots per thread) | The thread submitting the game's command lists was parked in texture upkeep in all 81 snapshots, waiting for reader threads. Those were hashing texture memory in 78 of 81. Four game threads were waiting on the host lock |
| Memory | 22 GB footprint, 27 GB of GPU memory in use. Memory is not a constraint |
| Same host benchmark, native arm64 against Rosetta | making a Metal texture view: 0.97 µs against 1.64 µs (1.7×); the cached path: 0.34 against 0.39 µs (1.15×) |

Probes of the platform on this Mac (small test programs, one or two runs each, so orders of magnitude):

| Probe | Result |
|---|---|
| CPU cost to encode one compute dispatch | about 0.1 µs, the same under Rosetta |
| GPU cost of each dispatch that must wait for the one before | about 2 µs |
| GPU cost of each encoder (pass) boundary | about 5–7 µs |
| 2,000 trivial dispatches, serial against concurrent | 4.9 ms against 0.8 ms |
| A handled write fault on a protected page | about 20 µs under Rosetta, 5 µs native |
| GPU SIMD width | 32 lanes, fixed; the console's is 64 |
| CPU features Rosetta reports to our code | AVX, AVX2, FMA and the bit-manipulation sets are hidden unless `ROSETTA_ADVERTISE_AVX=1` is set |

### 3.2 Measured by others

| Source | Machine | Result |
|---|---|---|
| Upstream PR 437, the only per-frame breakdown of the native route. It is a fork that had already cut texture work and added descriptor caches | M4 Pro 24 GB, Series S, 1280×720, top texture level dropped | 565 ms a frame (1.8 fps): host lock held 471 ms, of which rebuilding descriptors 251 ms; GPU 146 ms; about 8,200 dispatches and 4,300 draws |
| Upstream issue 258 | M5 Ultra 256 GB, upstream main, converter 4.0 beta 3, windowed | 0.6–1 fps, stable for 16 minutes, 22 GB used, picture black at the time |
| VIctory-NVIDIA (the leading Windows fork) | RTX 5070, 1440p output with DLSS Quality | 26–30 fps indoors; a third party measured about 17 fps in the open world on an RTX 4070 |
| Same project's notes | RX 7900 XTX | The frame went 280 → 124 → 75 → 46–65 ms; at 55 ms the single thread that prepares submissions took 48 ms and the card 41 ms |
| A replay of the game's own draws | RX 7900 XTX | 18.4 ms of GPU time: the game's work alone fits in a 33 ms frame on a card of that class, with native 64-lane waves |
| Wine route on a Mac (Halfwave), with a complete, lit picture, player control and saves | M4 Pro 48 GB, Series X | 3.1–3.4 fps indoors, 2 fps driving. Driving, the GPU is busy only 75–100 ms of a 500 ms frame |
| Wine route, GPU time of a complete frame, as testers reported it | 20-core Pro chips, Series X | 207 ms of a 334 ms frame (M4 Pro); 342 ms of a 529 ms frame (M5 Pro) |
| Same | 10-core M5, Series S at 720p | 113 ms of a 369 ms frame |
| Wine route on a larger GPU | M5 Max 128 GB | 3.4 fps median: no faster than the Pro chips, so that route is not bound by the GPU |

### 3.3 What the test gate found today

Upstream's CI runs on Windows, so it never runs the Metal tests. Three pull requests that were green upstream misbehave on this Mac:

- **#441** ends the Metal unit tests with a bus error, 3 runs of 3. Reverted from `integration`.
- **#271 and #329** together made 335 more shaders refuse in a world run. Reverted.
- **#438** (a draft) has a test that passes alone and returned wrong values once under GPU load. Still in; flagged.
- **#449** turned on a default that costs 140–160 ms a frame here. Still in; task 1.2 deals with it.

A present-pass test is flaky on upstream main itself here (3 failures in 30 runs). Two HLE tests failed 5 runs in 8 on upstream main; I fixed those. The lesson is in section 7: nothing joins `integration` on a green badge alone.

## 4. Why a frame is slow

A frame has 33.3 ms. The table says where it goes and where it has to go. Each "today" cell names its source, because the two sources disagree about the order: on this Mac texture work leads, on the M4 Pro fork descriptors do. Task 0.2 replaces this table with one measured here.

| Where the time goes | Today | Why | Budget |
|---|---|---|---|
| Texture upkeep | Dominant in this Mac's sample; 60–120 ms estimated elsewhere | Textures live in game memory in the console's tiled layout, so the host keeps converted copies. It finds changes by reading and hashing memory, and the submitting thread waits for that. The hashing runs under Rosetta with the CPU's vector features hidden | 2 ms |
| Copying textures back | 140–160 ms, measured here | Textures the GPU writes and the game reads are converted back on the CPU, under the host lock, from a 1 ms timer and every fence poll | 1 ms, on the GPU |
| Rebuilding descriptors | about 250 ms on the M4 Pro fork, after its own caches | The game writes about 40,000 descriptor records a frame with plain memory stores. For every draw and dispatch the host re-reads the bound tables (one system call per table) and rebuilds each changed record | 2 ms |
| Indirect draws and dispatches | unmeasured | Each indirect record gets its own "gate": a newly allocated GPU buffer, a one-thread dispatch, two memory barriers, and for draws a separate compute encoder before the render pass. About 840 a frame for the world's geometry alone | 1 ms |
| Encoding Metal commands | 25 ms measured on the M4 Pro fork | 20–30 Metal calls per draw, no skipping of repeated state, one thread | 5 ms on the ordered thread |
| One lock for everything | multiplies the above | Every graphics call from every game thread, the 1 ms timer and all encoding take the same lock | Recording takes no shared lock |
| Crossing from game code to host code | 11–26 ms (estimate, uncounted) | Each call swaps a CPU register with two system calls (370 ns), an estimated 30,000–70,000 times a frame | 3 ms |
| GPU: commands in strict sequence | 20–50 ms (estimate from the probes) | Every pass waits for the one before, every dispatch for the one before it | 3 ms |
| GPU: the shaders' real work | unknown here | The only figure, 146 ms on an M4 Pro, is for a smaller profile at 720p with a third of the work missing. Scaled by GPU size alone it would be about 30 ms, but that scaling does not hold for the sequencing above, and the translation adds cost: every vertex and pixel read of game memory walks a software page table, 16-bit floats are emulated in software, 64-lane waves are split in two | 20 ms |
| GPU: work skipped today | unknown | Refused shaders drop their draws; the ray-traced passes run nothing | Part of the 20 ms, or left out on purpose |
| The game's own code under Rosetta | unknown | Never measured apart from host time | The game's main and render threads must each fit in a frame; see section 9 |

Three conclusions follow.

1. **The CPU side is an architecture problem, not a tuning problem.** Tuning the current design gets from 1 fps to perhaps 5. Reaching 30 needs what the Windows forks converged on, plus one thing they cannot do: descriptors resolved only when used, recording on many threads, one ordered submission thread, and encoding in parallel (their single preparing thread is their wall at 48 ms).
2. **The GPU side is the real unknown.** Encoding is nearly free; forced sequencing and the translated shaders' overheads are what cost, and a complete frame has never been measured on the native route. The single 19% reading at 1.3 s a frame would mean a quarter of a second of GPU-busy time per frame, which cannot be reconciled with the 30 ms scaling until the per-pass timing of task 0.3 exists. The Wine route's figures in section 3.2 are the best outside evidence: scaled by GPU size alone, a complete Series X frame would cost this GPU about 45–75 ms, over budget, and a Series S frame at 720p about 14–25 ms. That is an estimate from other people's runs through a different translation layer, but it points at the smaller profile with upscaling as the likely way to 30.
3. **Rosetta is a tax of 1.2–1.7× on host code, not the cause.** It becomes the wall only after the first two are dealt with. That is when to decide about it, with numbers.

## 5. Decisions the plan rests on

Each is my recommendation. Section 10 lists the ones that are yours.

**D1. Hard-fork the GPU host now; follow upstream for the shader translator until Phase 3.** Upstream's maintainer has said he is leaving speed alone until the picture is right. The rewrite in Phases 1–2 touches the same large files upstream edits daily, and splitting those files (task 0.6) ends clean merges in that area on day one. The translator keeps merging until Phase 3, when our own changes to it begin and it diverges too. The cost is real: many of upstream's expected correctness fixes are in the GPU host, and each one we want has to be ported by hand.

**D2. Measure first.** No performance change is accepted without a before-and-after from a live run, and from the replayer where the replayer can see the change.

**D3. Completeness runs beside speed, not after it.** Each gate reports both.

**D4. Stay on Rosetta through Phase 2, then decide** (section 8).

**D5. Use Metal 4 for the new submission path.** It mixes with classic Metal on one device and works under Rosetta (both checked on this Mac). It gives per-thread command buffers committed in order, one encoder for compute and copies, and explicit barriers. It also tracks no hazards for us, so it cannot be adopted before the host knows the game's own barriers (task 2.4).

**D6. Game patches carry no game bytes.** The limiter patch and the descriptor store-site patch identify their target by the build's hash, an address and a hash of the expected bytes.

**D7. Pin this Mac to macOS 27.** Apple has said macOS 27 is the last release with general Rosetta support.

**D8. Choose the console profile in Phase 0.** Series S or Series X changes every measurement, and the freeze reported upstream (#456) is on Series X. The choice is made on data from task 0.3 and then held fixed.

## 5a. Is this the right repo to start from?

**Yes, for this goal, with one test that could change the answer.**

There are two real starting points. Starting from nothing is not one: both share the same loader lineage, system-call layer and shader translator, and what is unique to this repo (the loader under Rosetta, the macOS system calls, the Metal backend, game memory shared with the GPU) is exactly what a restart would have to write again.

| | This repo (native) | The Wine route (Halfwave, on Apple's D3DMetal) |
|---|---|---|
| Today | About 1 fps, incomplete picture, does not stay up on this Mac | 2–5 fps on Pro-class Macs, lit world, player control, saves, 25-minute sessions |
| Rendering fixes from the Windows forks | Redone by hand: the Metal host is separate code | Inherited: same host code |
| What bounds a frame | Our own host design, which we can change | 130–400 ms a frame outside the GPU on Pro-class Macs, and an M5 Max was no faster than an M4 Pro |
| Layers we cannot change | Rosetta | Rosetta, Wine and D3DMetal (closed). Under Rosetta that route has to turn write tracking off and copy game memory whole |
| The same host code with none of those layers | — | About 33 ms of CPU a frame on the fastest desktop processors, by the Windows forks' own account |
| A way off Rosetta | The recompile, or a native renderer process | None |

If the goal were something playable at 10 fps as soon as possible, I would switch to the Wine route today. For more than 30 fps it has a ceiling I do not think it can break: its CPU cost is already at the whole frame budget on native Windows, and every layer between it and Metal adds to that and belongs to someone else. The native route is far behind and carries more work, but its costs are ours to remove.

**The test.** Task 0.10 runs Halfwave on this Mac. If its time outside the GPU is under about 60 ms a frame here, I am wrong and we switch. If it is 130 ms or more, as on the smaller Macs, the choice stands. Either way the run pays for itself: it measures a complete frame on this GPU and can produce the save Scene B needs.

## 6. The phases

Sizes: **S** is one focused work session for one worker, **M** is several, **L** is a multi-day piece with review, **XL** is weeks. All code sources named are GPL-3.0 and verified to exist.

### Phase 0. Foundations

| # | Task | Size | Notes |
|---|---|---|---|
| 0.1 | **A world run that lasts.** Find why the GPU hangs within three minutes on this Mac. Leads, cheapest first: the converter's 4.0 default that enables NaN and infinity fast-math (the stable upstream run on this hardware used a beta); garbage indirect records, guarded for dispatches and for draws only in `integration`; runaway shader loops. Then the crash on exit, the first-world-frame watchdog, and the Series X freeze of upstream #456 | L | Nothing else can be measured until this holds. `VICTORY_TRACE_GPU_FAILS` and `VICTORY_TRACE_COMMITS` name the failing pass |
| 0.2 | **Frame-time breakdown, CPU.** Per frame: time each thread holds and waits for the host lock, by kind; the descriptor path split into scan, system calls, residency updates and view creation; texture upkeep; copy-back; page tables; encoding; counts of crossings, mirrors, gates, passes, encoders, and of the game's own barriers | M | Off by default behind one switch. Upstream PRs 437 and 487 have versions to learn from |
| 0.3 | **Frame-time breakdown, GPU.** Timestamps at encoder boundaries, summed by pipeline; then one experiment on a captured frame with dispatches forced concurrent, to split sequencing cost from real work. Run it on both console profiles | M | Port upstream PR 484. Per-draw timing is not available on Apple GPUs; per-pass is |
| 0.4 | **Every pipeline built ahead.** A complete pipeline archive for this Mac and a warm-up command, so no draw is put off and the first world frame does not stall | M | A warm cache is a precondition for every measurement, and each translator change makes it cold again |
| 0.5 | **Benchmark harness.** Scripted input to Scene A; a fixed frame span; three runs; median, slowest 1%, coverage by the strict definition | M | Extends `tools/macos/run-summary.sh` |
| 0.6 | **Split the giant files.** `native/host.rs` (3,400 lines) and `gfx.rs` (4,600) cut into modules along the lines of Phases 1–2 | M | So several workers can work without editing the same file. This is the point of no return for D1 |
| 0.7 | **Frame recorder and replayer.** Capture a few world frames with the memory they read; replay them without the game; CPU time per phase, GPU time per pass, image comparison between two builds | L | Start from j1503/Mangrove (`native/record.rs`, `replay.rs`). It is 387 commits from upstream and captures at the host's command level, so it needs real porting, and it cannot see anything upstream of that level: patched game stores, DirectStorage writes, write faults, crossings and lock waits are measured live only. Its capture format will not survive task 2.1; a capture at the level of the game's own calls replaces it then. Captures are game data and stay outside the repo |
| 0.8 | **The fork's gate.** One script: Metal tests ten times, shader corpus sweep with no regressions, replay image comparison, a ten-minute live run, frame-time thresholds | M | Replaces trust in upstream's Windows-only CI |
| 0.9 | **The game's own time.** Time the game's main and render threads' path through a frame, outside host calls. Also try telling the game it has 8 cores (today it is told 36), and check which cores macOS gives the threads that matter: thread priority and affinity requests are ignored today | M | The first kill criterion (section 9). Summed CPU time would mislead, because the game's job threads spin |

| 0.10 | **Run the Wine route on this Mac as a measuring instrument.** Build Halfwave (the leading Mac Wine fork) and read its frame split in the same scene | M | It answers three things: whether this repo is the right base (section 5a), what a complete frame costs on this GPU, and it can produce the free-roam save Scene B needs. Needs Apple's Game Porting Toolkit, which you download |

**Gate 0:** ten minutes in the world without a GPU error, three runs of three; one command prints the frame's CPU and GPU breakdown for Scene A, repeatable within ±5%; a written estimate of a complete frame's GPU time on the chosen profile, with the section 9 check applied.

**Order of the first moves:** 0.1 alone and first. Then 0.6. Then 0.2, 0.3, 0.4 and 0.9 at once (four workers, different files). Then 0.7, with 0.5 and 0.8 beside it.

**Cheap experiments to run during Phase 0,** each a one-line switch or a few lines, each measured live: copy-back off; `ROSETTA_ADVERTISE_AVX=1` for the hashing; a faster non-cryptographic hash in place of the current one; the Series S profile; 8 reported cores.

### Phase 1. Remove the serial CPU cost

Ordered by today's evidence on this Mac; task 0.2 can reorder it.

| # | Task | Size | Notes |
|---|---|---|---|
| 1.1 | **Textures: be told what changed.** DirectStorage already reports the pages it writes when it reads into mapped pages, and on macOS that report is discarded; reads into plain addresses have no report at all and need one added. Feed both to the texture cache so streamed textures are known changed without reading and hashing. Compare before converting, since half of repeated uploads were identical in one Windows measurement | M | How much of texture change is streaming is not measured yet; 0.2 says |
| 1.2 | **Copy-back on the GPU.** Convert GPU-written textures back into the shared game memory with a compute shader, off the CPU and off the lock. Until then, off by default | M | The game is shown fence values only after copy-back has run, so the design of 2.3 and 2.5 depends on this |
| 1.3 | **Textures: convert on the GPU.** Move the tiled-to-linear conversion to a compute shader reading the shared memory | L | New work; no sibling project has one |
| 1.4 | **Textures: catch the remaining CPU writes with write protection,** for large textures only, unprotecting the widest safe range per fault | M | A fault costs 20 µs under Rosetta, so this is for the rare case, after 1.1 |
| 1.5 | **Descriptors: be told, don't look.** Patch the game's six store instructions so each store marks its slot in a host bitmap; build records only for slots a draw actually reads; keep a checking mode that compares the marks with a full scan | L | Port from halfwave50 (`descriptor_sites.rs`, `descriptor/reports.rs`), which already runs under Rosetta. Under D6. On Windows, building only what draws read was the largest single gain (280 → 124 ms) |
| 1.6 | **Descriptors: stop rebuilding.** Check each table once per submission; read heap memory directly; cache the built entry by the record's identity; cache texture views; fewer residency updates | L | The M4 Pro fork still spent 251 ms after its own caches, so the gain here is uncertain until 0.2 splits the cost. Batching residency updates caused a kernel panic on that fork: at most one add or remove per allocation per commit |
| 1.7 | **Indirect records: cheap gates.** No buffer allocation per record; gate memory from a ring; one gate dispatch for consecutive records where no dispatch in between writes them | M | Gates cannot be merged across a dispatch that writes the next record, and their ordering relies on Metal's tracking today |
| 1.8 | **Page tables: update in place** from map and unmap events | M | The pool table changed about 2,600 times a second in one upstream run |

**Gate 1:** host work under 60 ms a frame, measured live over the fixed frame span; estimate 5–10 fps. If the game's own time or the GPU already dominates here, the next two phases swap.

### Phase 2. Concurrency

| # | Task | Size | Notes |
|---|---|---|---|
| 2.1 | **Recording without the shared lock.** A list call appends to its own list. Shared pointers become thread-safe or plain data: about 130 uses across three files in a 30,000-line module | XL | The largest structural change. Design from VIctory-NVIDIA `list/thin.rs` |
| 2.2 | **Translate on workers while the game still records.** Legal because the console's GPU also reads heaps and constants only when a list runs | L | A contributor's attempt at more workers under Rosetta ran slower; measure thread placement (0.9) first |
| 2.3 | **One ordered submission thread.** It commits in the game's order, across all queues, presents included; fences are signalled when the GPU has really finished | L | Design from VIctory-NVIDIA `queue/behind.rs`. Watch input latency: frames queued ahead are bounded |
| 2.4 | **The game's barriers, concurrent dispatch and parallel encoding, as one redesign.** Decode the game's own barrier calls (ignored on macOS today, and only approximated on Windows); run dispatches concurrently between barriers; then encode on several threads with Metal 4, the ordered thread committing | XL | Metal 4 tracks no hazards, so parallel encoding cannot come before the barrier model. How often the game places barriers is counted in 0.2; the probe's 6 ms → 0.5 ms assumed one in 16 |
| 2.5 | **Waits between queues stay on the GPU.** The host records every value the game's queues wait for, so a wait becomes a GPU event, not a round trip through the CPU | M | |
| 2.6 | **A fast path for the hottest calls.** Hand-written stubs for the most frequent list calls that append without swapping the register and without a lock | M | Only if the crossing count from 0.2 justifies it |
| 2.7 | **Fewer passes.** Merge adjacent passes with the same targets; fold clears in; copies inside the compute encoder; residency sets attached to the queue | M | Technique from DXMT |

**Gate 2:** no game thread blocked on a host lock or a full queue for more than 1 ms a frame (waiting on a GPU fence is not counted); the ordered thread's work under 10 ms a frame; a 30-minute soak run with no growth in frame time. Estimate: 12–20 fps. **This is also the Rosetta decision point (section 8).**

### Phase 3. GPU time

Ordered by what task 0.3 shows, re-measured at full coverage.

| # | Task | Size | Notes |
|---|---|---|---|
| 3.1 | **Converter settings.** Target this GPU family and OS; drop the bounds check where the translator already bounds; settle the fast-math default found in 0.1 | S | |
| 3.2 | **Cheaper reads of game memory.** World geometry is the hard case: its pages are mapped out of order, which is why every read walks the table today. Bind a contiguous alias of the range where one can be made, and cache one lookup across reads of the same vertex | L | |
| 3.3 | **Native 16-bit floats,** keeping exact software rounding only where the console's mode needs it | L | Needs 16-bit types added to a hand-written DXIL emitter. M5 GPUs double 16-bit float speed |
| 3.4 | **An optimiser for our own output.** Common-subexpression removal and constant folding before the converter, which does not optimise | M | |
| 3.5 | **64-lane waves done once, properly.** Two 32-lane halves that exchange only masks and lane reads, with an analysis that skips exchanges nobody needs | XL | Protocol from XCL (`docs/wave64-on-wave32.md`), measured there at 1.04–1.11× when no exchange is left. Also removes several classes of refusal. Apple GPUs before the next generation give no forward-progress guarantee to a spinning wave, so the barrier form is preferred |
| 3.6 | **Fewer pixels.** The profile choice of D8; then replace the game's own upscaling pass with MetalFX | M to unknown | No call into the game's upscaler has been seen in a native run yet, so the place to intercept is unconfirmed |

**Gate 3:** GPU under 25 ms a frame at full coverage; 30 fps held over the fixed span, live.

### Phase 4. Past 30

| # | Task | Size | Notes |
|---|---|---|---|
| 4.1 | **Lift the limiter.** Patch the two places the game reads its frame-rate setting; a host frame clock with a selectable interval | S | Port from VIctory-NVIDIA `frame_rate.rs`. Under D6 |
| 4.2 | **Pacing and latency.** Even frame delivery to the display; input-to-picture delay measured | S | |
| 4.3 | **Streaming at real speed.** DirectStorage reads run at about 28–79 MB/s today; at 30 fps the game moves through its world many times faster | M | Could bite earlier; watched from Gate 1 on |
| 4.4 | **Headroom.** Whatever the profile says is next | — | |

**Gate 4:** above 30 fps rendered, with the picture and stability standards of section 2, on Scene B.

### 6.5 Track: completeness

- **Coverage, by the strict definition, is tracked from Phase 0** and reported at every gate with the list of missing passes.
- **Upstream's fixes are the main source for the translator;** GPU-host fixes are ported by hand (D1).
- **Ours:** the wave work in 3.5; the culling shaders that leave geometry missing; the seven pipelines that crash Metal's compiler; the largest refusal class in today's runs (258 shaders, a buffer field the table gives as zero).
- **Ray tracing is left out on purpose at first,** as the Windows forks do, with a flat ambient term standing in. Its box and triangle tests are done in software here, so it is likely the most expensive thing in a complete frame. It comes back only if Gate 3 leaves room.

### 6.6 Track: stability

- **Phase 0 starts here** (task 0.1).
- **The Series X freeze (upstream #456)** hit 5 runs of 5 on a 128 GB Mac and is unclaimed upstream.
- **Soak runs** join the gate at Phase 2; one Windows fork saw frames drift from 90 to 160 ms over a long session.

## 7. How the fork operates

- **Branches.** `main` mirrors upstream by fast-forward. `integration` is the fork's line. Each of our changes is developed on its own branch.
- **Intake of upstream work.** A pull request joins only after the gate of task 0.8 passes with it on this Mac. One merge commit each, so any can be reverted alone.
- **Workers.** I split each phase into tasks with a named set of files. Two workers never edit the same files. Each task comes back with its numbers and test results, and I check the diff and rerun the gate before it joins.
- **One game at a time.** Live runs and GPU timings need the whole machine. The replayer lets CPU-side work on the host's command path be measured while another run has the GPU.
- **Rules that stay.** Nothing from the game in the repo; captures, dumps and corpora stay outside it; no game bytes sent anywhere; new diagnostics off by default and documented; guesses about console behaviour marked.

## 8. The Rosetta decision (at Gate 2)

By Gate 2 we will know three numbers we do not know today: the host's remaining CPU time per frame, the crossing count, and the game's own time.

| If the numbers say | Then |
|---|---|
| The frame fits in 33 ms under Rosetta | Stay. Do nothing more until Apple forces it |
| Host rendering work is what is left, and it would fit at native speed | Move the renderer to a native arm64 process. The game's GPU memory is already made of shareable memory objects, and the command stream of Phase 2 is the interface |
| The game's own code is what is left | The recompile is the only lever. It has never reached the world, its speed on the game's code has never been measured, and an arm64 process cannot map the low 4 GiB the game asks for (an Apple engineer has described an entitlement that may lift this; it is not in Apple's reference). Start it as its own project: bring over only its lifter and its calling-convention layer, and get one run to the world with a measured comparison first |

Separately from speed, Rosetta's end after macOS 27 means the fork eventually needs one of the last two anyway (D7 buys the time).

## 9. Risks, and what would stop the project

| Risk | How we find out | What then |
|---|---|---|
| **A complete frame's GPU work is far over budget:** more than about 100 ms on the cheaper profile with dispatches allowed to overlap | Task 0.3, at Gate 0 | 30 fps needs a 4× GPU-side reduction from shader work alone, which I would not promise. Stop and re-scope with you: a lower target, fewer pixels, more passes left out |
| **The game's own main or render thread needs more than a frame under Rosetta** | Task 0.9, at Gate 0 | Go straight to the recompile question (section 8), or accept a lower target |
| **The world cannot be kept up** on this Mac | Task 0.1 | Nothing proceeds until it can; this is the first week's whole job |
| **Patching the game's stores or limiter does not survive a game update** | The patches check a hash and refuse to apply | The scan stays as the fallback; re-derive the addresses for the new build |
| **The concurrency rewrite breaks ordering in ways that only show as flicker** | Replay image comparison in the gate; a switch back to the serial path kept until Gate 3 | Fix under the replayer, where it is repeatable |
| **More threads make it slower, not faster,** because macOS places them badly or Rosetta contends | Task 0.9 | Explicit thread quality-of-service; fewer, pinned workers |
| **Upstream diverges faster than we can port** | Weekly count of GPU-host fixes we have not taken | Take fewer; the translator is what matters most from upstream |
| **A sibling fork gets removed** (two were taken down by GitHub this week) | — | Copy what we port now, with attribution |

## 10. What I need from you

1. **The definition of done in section 2.** In particular: is the Series S profile acceptable if it is what makes 30 fps possible, and do interpolated frames count toward "more than 30"?
2. **Ray tracing left out at first** (section 6.5): acceptable?
3. **Hard-forking the GPU host** (D1): this fork stops being mergeable back upstream in that area, and we port their GPU fixes by hand.
4. **Pinning this Mac to macOS 27** (D7).
5. **May workers look at rendered frames on this Mac** to judge whether the picture is right? Upstream's own instructions have agents read image dumps, but a frame is game content, so I want your word before any worker does. Without it, picture checks are yours alone and correctness work is slower.
6. **How many workers at once.** The plan can use four in Phase 0 and four to six in Phases 1 and 2.
7. **The Wine-route comparison (task 0.10, section 5a):** it needs you to download Apple's Game Porting Toolkit (a free Apple account works). Do you want it run before anything else?

## Appendix A. Code and ideas to borrow

| What | From | Licence | Adaptation |
|---|---|---|---|
| Frame recorder and replayer for Metal | j1503/Mangrove `crates/victory-gpu/src/native/record.rs`, `replay.rs` | GPL-3.0 | Medium to high |
| GPU time per pass | Upstream PR 484 | GPL-3.0 | Low |
| Descriptor store-site reports | halfwave50/VIctory-macOS-halfwave50 `crates/victory-loader/src/descriptor_sites.rs`, `crates/victory-gpu/src/descriptor/reports.rs` | GPL-3.0 | Medium |
| Threaded recording | trustno1-coder/VIctory-NVIDIA `crates/victory-gpu/src/list/thin.rs` | GPL-3.0 | High: design, not code |
| Ordered submission thread | VIctory-NVIDIA `crates/victory-gpu/src/queue/behind.rs` | GPL-3.0 | High |
| Limiter patch and frame clock | VIctory-NVIDIA `crates/victory-loader/src/frame_rate.rs` | GPL-3.0 | Low |
| Upscaler interposition | VIctory-NVIDIA's FidelityFX interposer | GPL-3.0 | Medium, if the call exists here |
| Wave64 on 32 lanes | xcl-dev/xcl `docs/wave64-on-wave32.md` | GPL-3.0 | High: protocol, not code |
| Pass merging, compact command lists | 3Shain/dxmt | LGPL-2.1-or-later | Ideas |
| Write-protection texture cache heuristics | shadPS4 (GPL-2.0-or-later), Xenia (BSD-3) | compatible | Ideas |

RPCS3 is GPL-2.0-only and cannot be copied from; ideas only.

## Appendix B. The research reports

| Report | Question |
|---|---|
| [A-gpu-frame-path.md](research/A-gpu-frame-path.md) | Where the host's CPU time goes in a frame, with file and line |
| [B-shaders.md](research/B-shaders.md) | What the translated shaders cost on the GPU and what is still refused |
| [C-execution-model.md](research/C-execution-model.md) | Rosetta, the arm64 recompile and a split-process renderer |
| [D-upstream-knowledge.md](research/D-upstream-knowledge.md) | Every measurement and experiment in upstream's tracker |
| [E-sibling-projects.md](research/E-sibling-projects.md) | What the other forks have solved and how fast they run |
| [F-apple-platform.md](research/F-apple-platform.md) | Metal 4, the shader converter, MetalFX, Rosetta, with probes run on this Mac |
| [G-emulator-techniques.md](research/G-emulator-techniques.md) | How other emulators solved the same seven problems |

## Appendix C. What the review changed

A second reviewer read the draft against the reports and the code. These are the changes it forced:

- **Copy-back** was measured as the largest single cost here and had no task. It is now task 1.2 and a budget row.
- **The descriptor caching task** claimed most of 250 ms. That figure was measured after a fork's own caches, so the claim is withdrawn and the store-site patch (1.5) is the main lever.
- **The gates** could pass with the goal far off: replay cannot see half of Phase 1, coverage counted commands that did no work, and timed runs compared different game states. Gates are now live, over fixed frame spans, with a strict coverage definition.
- **The GPU** was to be measured in Phase 3. It is now measured in Phase 0, with a stop condition.
- **Indirect calls** are not expanded as the first draft said (the game always passes one record); the cost is the per-record gate.
- **Parallel encoding and the game's barriers** are one redesign, not two tasks in different phases.
- **Six tasks were undersized** and are resized; the recompiler entitlement, thread placement, streaming throughput, long-session drift and input latency were missing and are added.
