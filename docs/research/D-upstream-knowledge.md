# D. What upstream already knows: world frame rate, bottlenecks, stability

Source: GitHub tracker of LakshanSivakumar/Native-Victory-macOS, read only, on 2026-11-27 (UTC, up to about 22:20). Main was at `b998bb65` (last moved 16:25 UTC); the maintainer's `preview/graphics-2026-11-28` branch is at `b3c1a1b0`. Every fact has an issue or PR number. **M** = measured by the commenter (numbers from a run or benchmark). **C** = claimed, estimated or inferred, not measured. "Fork" = a contributor's local branch, not main.

Raw dumps of every thread I read are in `research/raw/` next to this file (outside the repo).

---

## 0. The one data point from the target hardware

FastFatMetal reports from an **M5 Ultra, 256 GB, macOS 27.2.1** (#147, #258):

- `57b7ebd`: past the first-world-frame watchdog, crash one frame later (since fixed). Peak memory about 14 GB (#147, M).
- `49b5521`: about 2 min 30 s in the world, black, then `0xc0000005 at image+0x55e56f8`; peak RAM 21.8 GB; 868 shaders refused (#147, M).
- `b998bb65`, Series X (the default), windowed, MSC 4.0 beta 3 through `VICTORY_MSC_DYLIB`: world entered at frame 6537; **about 0.6 to 1 fps**; alive more than 16 min with no watchdog and no unhandled exception; RAM plateaued at 22.4 GB. Counters at frame 6912: `recorded=750509 encoded=670208 no_pipeline=227555 mesh=19078`. 374 to 488 shaders refused (#258, M). The picture was black. One cause was culler `898d9c1a5605ad81`, refused as "a cross-lane operation between host waves in divergent code" (#258, M).
- With `VICTORY_TRACE_RECORD_WRITERS=1` the same box died at `image+0x55e56f8` about 5 min into the world. The untraced run lived 16+ min. That fits the timing-dependent freeze of #456 (#258, M).

So on 256 GB, memory is not the limit (about 22 GB used). The open problems are frame time and a few timing-dependent stalls.

---

## 1. Frame-time composition (every measured breakdown)

Machine sizes for scale: every number below comes from a Pro or Max chip, except the Ultra row. The target has an 80-core GPU, roughly four times a Pro-class GPU (C: core counts are not stated in the threads). GPU-bound rows should scale with the GPU. CPU rows under the host lock will not, because that work runs on one thread.

| # | Source | Machine | Build / branch | Profile, res, switches | Frame | Breakdown (per world frame unless said) |
|---|---|---|---|---|---|---|
| 1 | #47 (M) | M5 Pro 48 GB | Wine + D3DMetal (64bitMango/VIctory-macOS) | Series X, title 1.0.2.1, >3,000 draws | **308.7 ms (3.2 fps)**, median of 97 samples | prepare 121.8 + GPU wait 125.2 + copy-back 52.8 ms, serial on one thread. GPU work 115–125 ms (was 150–158 before their shader fixes). GPU clock median 1,323 MHz (p90 1,517 of 1,620). Real shaders about 1.04x native through D3DMetal. One indirect dispatch went from 12.4 to 3.1 ms with four-dword loads. |
| 2 | #47 (M/C) | RX 7900 XTX / RTX 5090 | Windows forks | best world scenes | 18–24 fps | card busy about 41 ms a frame; the title's own draws took 18.4 ms in a replay on the XTX. "None reaches 30 fps in the world." |
| 3 | #446 (M) | M5 Max 128 GB | Wine route, "ScarlettMac Runtime Preview, perf recipe" | Series X | median 3.4 fps | none given |
| 4 | #179 (M, maintainer) | M5 Pro 48 GB | main before 2d4cd0a1 | warm, 60 s window | 1.6–1.7 s CPU (about 0.5 fps) | `ExecuteCommandLists` 53.4 of 60 s. In `sync_keys` (under the global lock): `mach_vm_read_overwrite` about 42%, blake3 about 7%, detile+upload about 50%. Other title threads wait behind the lock: `ResetX` 100 s and placed-view calls 63 s of waiting per 60 s. Metal encoding in no sample. View + heap entry about 2 µs. |
| 5 | #15 (M, Olima34) | M5 Pro 48 GB | `0133b82e` | Series S, windowed, warm, frames 2300–2700 | frames 2300→2700 in 23–33 s (about 12–17 fps; called "the world crawl" there, on an early build whose world drew little) | `glue::submit` holds the title lock **4.0–4.5 s of every 5 s**: about 60 submissions of about 75 ms each, max 0.3–1.3 s. GPU utilisation 4–87%, no CB over 1 s. Submit thread: about 1/3 `mapping_list` rebuild (about 96k entries per root view), about 2/3 `sync_keys` (read 68%, blake3 22%, detile 10%). |
| 6 | #179 (M, Olima34) | M5 Pro 48 GB | `49b5521b` + diagnostics | Series S, windowed, warm | frames 2300→2700 in 26 s | `submit` holds the lock 3.65 s per 5 s. |
| 7 | native-host.md "Texture sync without the host's lock" (M, maintainer) | M-series (M5 Pro 48 GB per #179) | after 2d4cd0a1 | Series S, warm, `VICTORY_HOLD_BYTE` | **0.38 → 1.17 → 1.73 world fps** (one run 2.57 over its last 75 s, #179) | One second of world: 45 submissions read 1,670 textures, 840 MiB (290 first time, 680 unchanged, 780 page by page) in 0.41 s off the lock (0.5 s reading, 0.44 hashing, 0.24 detiling on the 6 threads). Under the lock: 28 ms probing hot textures (up to 18,900), 81 ms probing blank ones, 94 ms uploading. Whole checks 790 and 410 MiB/s. |
| 8 | #380 (M, Ketan-Kapse) | M4 Pro 24 GB | fork on main 2a3b03d1 | Series S, windowed **1280x720**, warm; `VICTORY_METAL_RESIDENCY_SETS=1 VICTORY_CONSOLE_PIPELINES=0 VICTORY_STEP_OVER=pool VICTORY_UPSCALER=6 VICTORY_PIPELINE_TIMEOUT_S=15 VICTORY_TRACE_FRAME_TIME=1` | **1,257 ms wall (0.8 fps)**, mean of last 100 | host lock held 547 ms; `remirror_tables` 263 ms for about 114,000 descriptor mirrors; Metal encoding 25 ms (about 4,600 dispatches, 5,600 draws); **GPU 223 ms**; **kernel time of the command buffers 1,908 ms**. "Waiting for memory first, re-mirroring second." GPU in-use memory peak 18.6 GB, swap full. With `=heap`: 1.25–1.3 fps but OOM on 24 GB. |
| 9 | #437 (M, Ketan-Kapse) | M4 Pro 24 GB | #437 branch on b998bb65 | Series S, 1280x720 output; the #380 switches + `VICTORY_TEXTURE_DROP_TOP_MIP=1 VICTORY_OUTPUT=1280x720` | **565 ms (about 1.8 fps)**, last 100 frames of 11 min | host lock 471 ms, of which remirroring 251 ms for about 93,000 mirrors; **GPU 146 ms**; kernel time 310 ms; about **8,200 dispatches and 4,300 draws** a frame. 0 failed CBs, GPU memory peak 13.9 GB. |
| 10 | #396 (M, Ketan-Kapse) | M4 Pro 24 GB | fork (older base) | Series S, mode 1 | 0.8 → 1.6 fps over 10 min | a release rule for overlapped placed copies: 75,334 textures (19.3 GB) released; **kernel time per frame 1,908 → 720 ms**. |
| 11 | native-host.md residency paragraph (M, maintainer) | M5 Pro | main before heap sets | per-encoder `useResource` | **0.07 fps** (0.47 with heap sets) | world heap names about 37,000 allocations; kernel takes about **155 ms per drawing render pass** for the list; 35 such passes in one submission take >5 s with the GPU idle. |
| 12 | #8 (M, ItsMariusBC) | M5 Pro 24 GB | `4cf84c83` | Series S, windowed, `DROP_TOP_MIP=1`, default (per-encoder) residency | 0.3 fps | `VICTORY_TRACE_COMMITS`: GPU busy 315 of about 325 s; 91 CBs >1 s make 222 s, each 47–119 passes. With `VICTORY_PASSES_PER_BUFFER=1`: 10,964 passes, 179 s `gpu_ms`, none over 163 ms; the longest all sit at **145–163 ms whatever the shader**, i.e. the per-pass `useResource` cost. `cb_commit` 0 ms. 310 "held for a wait" lines, median 8.8 s. Same with heap sets: 0.5–0.8 fps, later run 1.5 fps (514 world frames). |
| 13 | #79 (M, Sandile-0511) | M5 24 GB | `76c001a` | Series S, per-encoder | 9 frames in 123 s | a local diagnostic committing each pass alone: GPU time of all passes after the world frame **1.6 s over 123 s of wall time**. Slowest CB 5.1 s GPU start→end. |
| 14 | #79 (M) | various | main | `VICTORY_METAL_RESIDENCY_SETS=0` | **12–14 s per frame** (maintainer); **20–24 s** (alexballvideos-netizen, M3 Max 36 GB, Series X); **about 13 s** (derz92, M5 Max 36 GB) | per-encoder naming. Stable, no time-outs. |
| 15 | #79 (M, Olima34) | M5 Pro 48 GB | 2a3b03d1 | Series S | `=1` gives about 0.3 fps vs about 1.6 with `=heap` | `=1` also keeps the pool buffers in a set. Slow buffers before a hang: 1.37 s total, 0.013 s GPU, 0.475 s kernel. |
| 16 | #79 (M, maintainer) | 48 GB Mac, recommended working set 38,338 MiB | b639c175 etc. | Series S, headless | – | slow buffers before a failure: `gpu 0.002s` while the buffer takes 1.1–1.8 s, many with 0 passes: the queue stalls, not one shader. |
| 17 | #258/#358/#462 (M, Olima34) | M5 Pro 48 GB | traced 300 s run | Series S, heap sets | – | only 7 CBs had ≥50 ms kernel time (0.31–0.36 s each), in 3 episodes about 25 s apart, on 3 queues at once, each holding the queues 1.5–3.3 s with GPU time near 0. An unchanged set of 30,000 textures or 8 GiB of wrapped memory costs **0.03 ms per CB** in an isolated test. "Not the fps ceiling." |
| 18 | #398 (M, Tarraga) | M4 Pro 48 GB | main `4cf84c83` | Series S, headless, 425 s | about 1.3 fps | **6,100–6,400 typed-buffer-view promotions** a world frame, 145k–149k live; one costs 1.58–1.64 µs under Rosetta (0.44–0.48 µs from a cache). Cache saves about 7 ms a frame under the lock (about 1%). |
| 19 | #279 + native-host.md (M, Tarraga) | M4 Pro 48 GB | branch checking whole heaps | Series S | 0.9–1.1 → **2.0–2.1 fps** (frames 1856–2240, 420 s runs) | null buffer views (address 0) retried after every pool-table change: 21,000–23,000 tries a frame before, none after. Merged (#279). The maintainer expects a smaller gain on main (#279). |
| 20 | #242 (M) | – | #15 samples | – | – | `mapping_list` rebuild about 1/3 of submit-thread CPU; fixed with an O(log n) lookup (merged). |
| 21 | #100 (M, maintainer) | M5 Pro | main af380ca + #100 | Series S | hang | `memory_table` → `PoolTable::mappings()` cloned on every page-table dispatch: 52 of 54 pump-thread samples. |
| 22 | #456 (M, derz92) | M5 Max 36 GB | b998bb65 + #437 + #358 | Series S | world frame 520 → 410 ms | "two local mirror speed-ups" (not described further). |
| 23 | #313 (M) | M3 Max 36 GB | 8fe4b63 | Series X default, heap sets | 1.3 fps cold; 1.4 then 0.6 warm | first world frame 12.5 s (cold) / 16.4 s (warm) with about 1,760 first binds. At frame 3200: `recorded=314377 encoded=194683 no_pipeline=221211`. |
| 24 | #8 (M, alicans) | M4 Pro 24 GB | main 582670f1 + local | Series S, `DROP_TOP_MIP=1` + `=heap`, `DEPTH_TWINS=0` | **3–4.5 fps for the first about 130 world frames**, then 0.15 fps | the drop came when host copies grew 3.6 → 10 GB in one frame with 1,739 first binds; the 19 frames after took 131 s. With pipelines not yet built: 0.2 fps (24,432 of 55,024 draws without a pipeline). |
| 25 | #258 (M, maintainer) | M-series (48 GB) | main, preview b3c1a1b0 | Series S | about 1 fps (main `4cf84c83`), about 1.3 fps (preview) | "I am leaving speed alone until the picture is right." |
| 26 | #456 (M, alexballvideos-netizen) | M3 Max 36 GB | main | Series X | frames 2048→2496 in about 6 min (about 1.2 fps) | – |
| 27 | #79 (M, alexballvideos-netizen) | M3 Max 36 GB | a3b26747 | Series X, `=0` | overall 18 fps over frames 1–1472, then 32 frames in 3.5 min | – |

**What the native rows agree on (C, my synthesis):**
- On the native host a world frame is **CPU and kernel bound, not GPU bound**. GPU time is 146–223 ms on an M4 Pro (#380, #437), but wall time is 565–1,257 ms. The rest is the host lock (471–547 ms), within it descriptor remirroring (251–263 ms), and kernel time of the command buffers (310–1,908 ms, mostly memory pressure and residency).
- About 8,200 dispatches and 4,300 draws a frame (#437), or about 4,600 and 5,600 (#380). Submissions are about 30–60 a frame (#15, native-host.md).
- No one has a per-pass GPU breakdown on the native path yet (#460). #484 adds it. The Wine route's 115–125 ms on an M5 Pro, and 18.4 ms on an XTX replay, are the only per-frame GPU-cost references.
- A large share of draws are not drawn at all (`no_pipeline` 227,555 of 750,509 on the Ultra; 221,211 of 314,377 on an M3 Max). So today's GPU time understates a correct frame's GPU time (C).

---

## 2. Bottlenecks identified

| Bottleneck | Who measured | What was tried | Gain | Status |
|---|---|---|---|---|
| **Texture sync under the global title lock** (read whole, hash, detile, upload per changed texture) | maintainer #179; Olima34 #15, #179 | 2d4cd0a1: read/hash/detile off the lock on 6 threads, gathered without list search, scanner baseline | 0.38 → 1.73 world fps (#179, M) | merged |
| ↳ unchanged textures read whole (about 410 MiB/s), about half read page by page | maintainer #179; Sheffy007 | #232 (back off unchanged whole checks), #252 (hot textures expire by submission serial: lock time 2.003 → 0.0004 ms per submission in a bench), #326 (reverse-mip probes, coalesced pool reads 3.66x faster, 13x fewer kernel calls; idle frame whole checks about 240 → 31.6 MiB) | bench only, no world fps | all merged (#326 in 4cf84c83) |
| ↳ still open per native-host.md | maintainer | – | – | open: probes cost 2 ms + 2 ms per submission (over 100 ms a frame at 30 submissions); hot textures cool one probe at a time; `mach_vm_read_overwrite` on 6 threads is only 2x one thread; the submit thread waits for its reads |
| ↳ negative result: more worker threads | Olima34 #179 | off-lock sync on 6 workers in 256 MiB batches (their own version) | **slower** (frames 2304→2418 in 48 s vs 26 s base), then 7 time-outs, watchdog, WindowServer freeze. Run deemed unreliable. Guess: workers compete with title threads under Rosetta; batch memory | abandoned |
| ↳ negative result: read from the pool mapping instead of `mach_vm_read_overwrite`; XOR detile hoisting (24.3 → 8.7 ms per 2048² at 16 B) | Olima34 #15 | – | profile shifted, **no fps gain** while sync stayed on the lock | detile part merged as #251 |
| **Descriptor remirroring** (`remirror_tables`) | Ketan-Kapse #380, #437; derz92 #43 | Ketan fork: unchanged entries skipped, per-resource stamps, view caches (#437) | still 251 ms for 93k mirrors on that fork | fork only (#437 draft) |
| ↳ title writes about 40k records a frame with plain stores | 64bitMango #43 (Windows forks: 60k–210k copied, 40k unannounced; avatarmanz "leave draws' tables to the draws" 280 → 124 ms) | store-site patch: Belobug/VIctory-Belobug-AMD patches six 32-byte stores in `+0x4d9efd0` (graphics) and `+0x4eec8e0` (compute); saved 15–16 ms on an XTX vs a 600k-slot scan | – | not started here. derz92 offered to port it behind a switch (#43). Olima34 warns that the byte check embeds game bytes, against AGENTS.md; use a hash or a structural check. On main, remirror only checks bound tables' first entries, so its cost differs from Windows' |
| ↳ world-entry store sites | derz92 #43, M5 Max 36 GB, Series S | `VICTORY_TRACE_DESCRIPTORS=sites` | 9 distinct sites; 77–84 changed records a frame (about 5,000 of 15,000 checked per 64 frames) at world entry | data only; steady-world numbers still missing |
| **Typed buffer views made again** (`newTextureWithDescriptor` under the lock) | Tarraga #47, #398 | a cache keyed by buffer, offset, width, format | about 7 ms a frame (about 1%) | #398 open (draft) |
| **Null buffer views retried** after every pool-table change | Tarraga #279 | settle address-0 views | 1.0 → 2.0 fps on a whole-heap branch; smaller on main (C, maintainer) | merged |
| **`mapping_list` rebuilt per root view** | Olima34 #15, Sheffy007 #242 | O(log n) lookup, gated remirrors | about 1/3 of submit CPU | merged |
| **Residency: per-encoder `useResource`** (about 155 ms kernel per pass, 37k–68k allocations) | maintainer (native-host.md); Sandile-0511 #79; ItsMariusBC #8 | heap residency sets (3009640b), default only on 32 GB and up; #198 attaches each set once per CB | 0.07 → 0.47 fps (maintainer) | merged. Irrelevant on 256 GB, where sets are the default |
| ↳ scoped, batched `useResources` for `=0` mode | Sheffy007 #382, #405 | DXIL heap-access analysis, batch API, Read vs Read\|Write | bench: 0.742 ms/pass over a 10k heap, 20x fewer names. No game run | #405 open |
| **Residency set re-wire episodes** (0.31–0.36 s kernel per CB, about every 25 s, 3 queues) | Olima34 #258, #462 | idea: a keep-alive CB so the device never idles (lautarocherro) | – | #462 claimed, nothing yet. Mostly a risk for the 5 s limit, not fps |
| **Kernel time from memory pressure** (24 GB) | Ketan-Kapse #380, #396 | release overlapped placed copies | kernel 1,908 → 720 ms/frame, 0.8 → 1.6 fps on a fork | closed (main has a safer rule via #359/#301) |
| **Host texture copies: memory** (two copies of every sampled texture; overlap) | Olima34 #79 (heap set: 30,300 textures 9.2 GB + 13 buffers 7.6 GB; 0 MB idle; 8.3 GB never named by a table); electrifie #8 (13,000 copies, about 7 GB during a load); alicans #356 (7,507 MiB copies over 1,566 MiB distinct; 0 identical shares) | #301/#359 byte budget + identical sharing + covered placed release (merged 582670f1, budget off by default); #348 `VICTORY_TEXTURE_DROP_TOP_MIP=1` (merged; heap set 3.6–4.7 GB smaller); #469 `=2` (open); #428 retired-epoch eviction, cross-VA overlap, unmapped-mip trim (open; OOM 20 → 0 on 16 GB); #458/#496 measure unmapped levels (open) | 16 GB: budget kept a run OOM-free for 22 min. 24 GB: only 310 MiB evictable per run (#301) | mixed; mostly a 16–24 GB problem |
| ↳ negative results | Olima34 #79; m0rff/Hayyan612 #294; Ketan #437 | time-based eviction (would save 0 MB); purgeable copies (only about 310 MiB qualify); `VICTORY_COVERED_CLEAR` ping-pong guard (gave up nothing) | – | abandoned |
| ↳ "one copy instead of two" | Olima34 #79 | – | – | the maintainer will not start it without a measurement of how much of the 9.2 GB is the second copy (#79) |
| **Missing pipelines / first binds** | many | prewarm on worker threads (146f7e9d); #335 pool = performance cores − 2 (cold boot: 39 of 52 s with >50 ms gaps → 7); #342 cache key; #263 export order (XPC compiler crashes 74 → 0, #181); budget backstop (3a03e6ed) | first world frame still 12–30 s with about 1,700–1,800 first binds (#313, #392, #430) | merged; first-bind stall remains |
| ↳ BVH builder pipelines put off past the frame budget | Tarraga #492 | #495: never put off; held back together if one fails (port of VIctory-macOS #481) | 28 of 52 programs lost about 7,700 dispatches in 77 s | #495 open |
| **Command buffer length** (time-outs at 5 s) | Tarraga #296 | `VICTORY_PASSES_PER_BUFFER` (default 0 after review). Each piece reattaches residency sets; first version page-faulted without that | 13 time-outs/600 s → 0 in some runs; one piece of 8 passes still took 6.3 s | merged, off by default. Did not stop the real hang (#79, which was stale indirect records) |
| **Submission encode on one thread** | Hayyan612 #461 (proposal, citing cool_fox) | step 1 `VICTORY_SUBMIT_TIMING=1` (#487) | Ketan measured encoding at only 25 ms (#380) | #487 open; step 2 not started |
| **GPU time per pass unknown** | Hayyan612 #460 | `VICTORY_PASS_TIMING=1` (#484) | – | #484 open (draft) |
| **Rosetta** | – | arm64 recompile (#115, `native/arm64-run`) | boots to the intro at 30 fps (#115); end to end on an M5 Max 128 GB, world encoded, no picture (#446). No world fps measured | paused by the maintainer (#21); #115 has changes requested |

---

## 3. Fastest known configurations

| Config | Machine | World fps | Picture | Source |
|---|---|---|---|---|
| Wine + D3DMetal (64bitMango) | M5 Pro 48 GB | 3.2 (308.7 ms) | world renders | #47 (M) |
| Wine, ScarlettMac Runtime Preview "perf recipe" | M5 Max 128 GB | 3.4 median | reaches the world | #446 (M) |
| Windows forks | RX 7900 XTX, RTX 5090 | 18–24 in best scenes | – | #47 (C/M) |
| **#437 branch** (Ketan-Kapse), on b998bb65: `VICTORY_CONSOLE_PIPELINES=0 VICTORY_METAL_RESIDENCY_SETS=1 VICTORY_TEXTURE_DROP_TOP_MIP=1 VICTORY_OUTPUT=1280x720 VICTORY_UPSCALER=6 VICTORY_STEP_OVER=pool VICTORY_PIPELINE_TIMEOUT_S=15` | M4 Pro 24 GB, Series S | **about 1.8** (565 ms) | **lit**: geometry, textures, sky, sun, characters, HUD. Faults: speckle in dark interiors (screen-probe GI), sun shadows incomplete (cascade shadow compute refused), no hair, purple/green noise | #437 (M). derz92 reproduced the lit picture on an M5 Max 36 GB (#437, M). Caveats: `resolution.rs` and the step-over code compare title bytes at fixed offsets, which may break the "nothing from the game" rule; it breaks one upstream shader test; a warm-cache stall at frame about 1490–1570 on derz92's Mac (#437) |
| Ketan fork + overlap release | M4 Pro 24 GB | 1.6 | lit | #396 (M) |
| #380 fork with `=heap` | M4 Pro 24 GB | 1.25–1.3 | lit, but OOM on 24 GB | #380 (M) |
| main after 2d4cd0a1 | M5 Pro 48 GB, Series S | 1.73 (one run 2.57 over its last 75 s) | black at the time | #179 (M) |
| Tarraga's whole-heap branch + #279 | M4 Pro 48 GB, Series S | 2.0–2.1 | – | #279 (M) |
| alicans, main 582670f1 + local, `DROP_TOP_MIP=1`, `=heap`, `DEPTH_TWINS=0`, `HOLD_BYTE` | M4 Pro 24 GB | 3–4.5 for the first about 130 world frames, then 0.15 | – | #8 (M) |
| maintainer preview `b3c1a1b0`: `VICTORY_GUESS_GRAPHICS=1 VICTORY_DEPTH_TWINS=0 --console series-s` | 48 GB M-series | about 1.3 | lit scene about 99% filled; shards, rays, missing triangles; fog/exposure/sky unreliable (400–500 compute jobs dropped a frame) | #258 (M) |
| main b998bb65, Series X, defaults | **M5 Ultra 256 GB** | 0.6–1 | black at the time (culler refused) | #258 (M) |

Takeaway (C): no native configuration has passed about 2 fps steady in the world. The best lit native picture is #437 at 1280x720 with the top mip dropped and stream pipelines. Main plus preview is about 1–1.3 fps.

---

## 4. Stability blockers in the world

| Blocker | Signature | Reproducibility | Profile | Status |
|---|---|---|---|---|
| **GPU hang on stale indirect records** | an ExecuteIndirect dispatch reads [510, 1182027346, 1314076063]; or an indirect draw [3, 864026624, 0, 0]; `kIOGPUCommandBufferCallbackErrorTimeout`/`Hang`, then "never reported on", then the title watchdog | 5 of 5 world runs froze at +110–190 s without the dispatch guard (Olima34, #79); 1 of 5 hung from the draw (#459) | Series S mostly; seen on X | dispatch guard (2^22 groups) **merged** in 4cf84c83 (#383); draw gate **#459 open**, 5/5 clean runs. Producers of the garbage records not found. One host cause found: heap buffer views held by one pool run are not mirrored again when the title maps other pages under the address (>2,048 views moved in one run) (#459). Root cause also includes refused `eee76bf6265f33bb`, which never writes the [0,1,1] init of 25 RT-pass records (#258); #438 (lockstep for multi-wave groups) may translate it |
| **Job thread spins at `image+0x50eb80f`; main thread waits; watchdog fault `image+0x2215c35` then `image+0x55e56f8`** | a SwissTable lookup with no "absent" exit looks up a handle whose slot generation has moved on: a use after free in the title, ordered by timing (#456, alexballvideos-netizen) | **5 of 5** new-game runs at about 282 s on an **M4 Max 128 GB, Series X**; also 3 of 3 when loading a save (Series X and S). 1 of 6 on an M3 Max 36 GB. derz92: none in 6 runs of a faster build, 3 in about 9 runs of slower builds. "Faster Macs hit it more" (C) | **Series X on large-memory Macs**; Series S did not freeze in 2 new-game runs | open, unclaimed. Copy-back hypothesis withdrawn (#456). #472 (non-monotonic fence signals over `MTLSharedEvent`, Sheffy007, claimed) cites #456 as a possible link (C). Most relevant blocker for an Ultra |
| **Title watchdog** (12 s with no new frame, or 30 s heartbeat) | deliberate null write at `image+0x23cf683` or `+0x2215c35`, then the crash reporter faults at `image+0x55e56f8` (#404, #42, #15) | any long stall: first world frame with about 1,700 first binds, GPU stalls, OOM | both | worked around with `VICTORY_HOLD_BYTE=1471b6330:1` (#107; used in #8, #79). `0x55e56f8` is only the reporter faulting; always look for the first fault (#404) |
| **"Building" pool full at low fps** | `int3` at `image+0x5149aec` | Wine: about 8 min, about 185 world frames at 3–5 s a frame (#42). Seen natively once at frame 2145 (ItsMariusBC, #8) | – | workaround: `VICTORY_SKIP_TITLE_INT3`, or patch the pool size (#42, C). Goes away at a normal fps (C) |
| **Stranded GPU memory and WindowServer freezes** | 18–40 GB "In use system memory" left after exit; WindowServer watchdog; Mac reboots | many runs on 24–48 GB, and on an **M4 Max 128 GB** after a run of SIGTERM stops (#79, maaalrey) | both | #358 (drain + empty residency sets on signal) merged at 9830ce50; the fatal-fault hook commit still open. Does not help when the GPU itself runs endless work; only gating it (#383, #459) does (#357) |
| **Freeze with the record-writers trace** | SIGSEGV in `glue::trace_record_dispatch` | 2 of 3 runs with `VICTORY_TRACE_RECORD_WRITERS=1` (#258) | – | open; "do not trust runs with the switch" (maintainer) |
| **Silent 30 s freeze at the first world frames** | no CB in flight, 46–47 title threads in `WaitForSingleObject` | 5 of 14 runs with `VICTORY_TRACE_GPU_FAILS=1`, 0 of 9 without (#258, Olima34) | Series S | open; timing-sensitive |
| **Warm-cache cutscene stall** | presents stop at frame about 1490–1570, 260% CPU, main thread in `WaitForSingleObject`, the #456 stack | 2 of 2 on #437's tree (derz92, M5 Max), gone in faster builds | Series S | folded into #456 |
| **Frame-800 crash, windowed** | null write in title code, `image+0x55e56f8` | 2 of 2 windowed, 0 of 2 headless; M1 Max 64 GB, Series X (#404) | Series X | open; explained as watchdog after a stall or the #456 path |
| **Residency-set kernel panic** | `"Memory object not found in fMemoryCountedSet or fPendingMemorySet" @IOGPUGroupMemory.cpp:286` | once, with deferred `commit()` that removed and added the same allocation (#380) | – | avoid: at most one add or remove per allocation per commit (#437) |
| **Kernel re-wire episodes** | 0.3 s kernel per CB on 3 queues every about 25 s | M5 Pro 48 GB (#462) | Series S | open, claimed |
| **Wired memory reaches the working set (36 GB, Series X)** | heap set up to 24,944 MB; wired 28.25 GB = `recommended_working_set_mib=28753`; time-outs at about 170 s | M3 Max 36 GB (#79) | Series X | open. On 48 GB wired is 38–40 GB (#79). On 256 GB the Ultra used 22.4 GB RAM (#258) |
| **Host SIGSEGV with no crash report** | 2 of 3 runs, 20–90 s into the world | maintainer, c1b95875 (#258) | Series S | cause not found; #474 (log fatal signals) open |
| **Metal compiler service crashes** | `XPC_ERROR_CONNECTION_INTERRUPTED`, `allocatePhysRegs` | was 74/13/0 per run on an M4 Max 128 GB | Series X | fixed by #263 (0/0/0, #181); also 0 on an M5 Max 128 GB headless 400 s |
| **Minimised window stalls presents** | – | – | – | fixed (#341) |

**Large-memory Macs on Series X (the user's case):**
- M5 Ultra 256 GB (#258): 16+ min stable untraced; died after about 5 min with a tracer (timing).
- M4 Max 128 GB (#456): #456 freeze in 5 of 5 runs at about 282 s; WindowServer hung after repeated SIGTERM stops (#79).
- M5 Max 128 GB (#181, ShadyUnderLight): 400 s headless, 0 compiler errors. No stability notes.
- M5 Max 128 GB (#446): x86-64 and arm64 hosts both ran 299 s with no GPU errors.
- M1 Max 64 GB, Series X (#404): frame-800 crash windowed, 2 of 2.
- What Series X costs: `title_memory_mib=13824` vs 7776 for Series S (#79); heap set about 25 GB (#79). Above 24 GB the run script defaults to Series X (#324, #325).

---

## 5. Correctness state of the world picture (latest comments)

- **Main** (`4cf84c83`/`b998bb65`): a real but far-too-dark picture; shards, white patches, missing objects (#258, maintainer).
- **Preview `b3c1a1b0`**: lit with `VICTORY_DEPTH_TWINS=0`. The depth-twin cause is not found; #439 (Sheffy007) lights it with twins on (peak 0.66 vs 0.84 twins off, Series X, alexballvideos-netizen). Olima34 found the twins are copied across queues (5 queues, 1 graphics + 4 compute), and fixing that alone did not restore the scene. His next suspect: comparison sampling of 104 twinned shadow maps (#258).
- **Biggest fault per the maintainer**: flying shards, fence panels and rays. Cross-page loads were partly fixed on the preview. Vertex buffers, index buffers and blits still resolve only the first pool page (#442/#443 open).
- **400–500 compute jobs dropped a frame** (preview); a large share of draws have no pipeline (#258); `no_pipeline` 227,555 of 750,509 on the Ultra.
- **Refusal classes**, most recent counts:
  - derz92 (#4, M5 Max, 434 distinct): "a descriptor read only as data" 177; "neither loaded nor built" 106; "lane mask read as data" 30; "built around a table in the code" 26; "lane-mask join … host's lanes" 18; cross-lane between host waves 12.
  - #392/#430 (16 GB, b998bb65): "a view address field the table gives as 0: a buffer's stride or swizzle" 136–154; "neither loaded nor built" 63–71.
  - Ultra (#258): "view address field … 0" about 222; "neither loaded nor built" about 80.
- **Culling**: `898d9c1a5605ad81` is refused (cross-lane, divergent code) and is the sole holder of the mesh record buffers on Series X on the Ultra (9 of 11 presents) (#258). #253 lifted 2 of 3 others.
- **Ray-traced passes** never run: `eee76bf6265f33bb` is refused (27 shaders in its class; #438 may lift it) (#258).
- **Cascade (sun) shadows**: 23 cross-lane-divergent compute shaders refused (#437). The sun shadow texture (fmt 86, 2560x1440) stays all zero on main (#258).
- **Series X picture writer** `1dade93f8f5a7235` refused as "a hardware SGPR input" (#432; #451 open).
- **Tone map**: inputs untracked or placed-dim1 (#258).
- **Typed buffer views inside a 16-byte unit** read 0 and lose stores (#491/#497 open).
- **Copy-back** (#46, `VICTORY_TEXTURE_BACK`): on by default per the ROADMAP; #449 proposes it as the code default. With full copy-back, derz92 saw blocky pink/green noise in one run (#449).
- Hair missing, GI speckle (#380, #437). Skinned cloth vertices misplaced (#258, Ketan).

---

## 6. Tools people built

**In this repo (main unless noted):**
- `tools/macos/run-summary.sh [log]` and `--compare before after`; `tester-report.sh` scrubs logs (AGENTS.md, #392, #430).
- Corpus sweep `cargo run -p victory-shader --example sweep` plus `tools/corpus/compare.sh`, by output fingerprint (#286, AGENTS.md). Boot dumps via `VICTORY_DUMP_REFUSED`, `VICTORY_DUMP_ALL_SHADERS`.
- Trace switches:
  - texture and memory: `VICTORY_TRACE_TEXTURE_SYNC`, `VICTORY_TRACE_HEAP_SET=<frames>` (#292), `VICTORY_TRACE_RESIDENCY`, `VICTORY_METAL_REQUEST_RESIDENCY`;
  - GPU: `VICTORY_TRACE_GPU_FAILS` (slow and failed CBs with GPU and kernel times, indirect records as read by the GPU), `VICTORY_TRACE_COMMITS` (#8, preview);
  - passes and targets: `VICTORY_TRACE_PASSES=<dir>,…`, `VICTORY_TRACE_TARGETS`, `VICTORY_DUMP_TARGETS`;
  - descriptors and records: `VICTORY_TRACE_DESCRIPTORS=1|sites` (#119, #127), `VICTORY_TRACE_RECORD_WRITERS`;
  - threads and pacing: `VICTORY_DUMP_THREADS=<s>`, `VICTORY_COUNT_GREEN` (present pacing);
  - other: `VICTORY_TRACE_OWNERS`, `VICTORY_PROFILE=30` (#8).
- `VICTORY_TRACE_TITLE_LOCK` (preview `bbe129fe`, `3178ee4c`: lock hold by kind, ExecuteIndirect time under the lock).
- Open PRs: `VICTORY_SUBMIT_TIMING` (#487), `VICTORY_PASS_TIMING` (#484, `MTLCounterSampleBuffer` at stage boundaries, top 12 passes every 10 s), `VICTORY_TRACE_UNMAPPED_LEVELS` (#496), `VICTORY_TRACE_TEXTURE_OVERLAP` (#355); run-summary support for the first and third (#500).
- Ketan's #437 branch: `VICTORY_TRACE_FRAME_TIME` (per present: lock hold by kind; execute, prep, mirror and encode times; GPU and kernel time of completed CBs). This produced the best breakdown (#380, #437). Also `VICTORY_TRACE_TEXTURE_MEMORY` (#396).
- alexballvideos-netizen's branch: `VICTORY_TRACE_UAV_WRITERS=<fmt>x<w>x<h>`, `VICTORY_DEBUG_SKIP_COMPUTE=<hash>` (#258).
- Benchmarks in tests: `per_encoder_residency_10k_textures_benchmark` (#405), `typed_view_cost` (#398), `bench_streamed_texture_sync_pool_reads_and_mip_probes` (#326), `bench_hot_texture_serial_cooling_under_probe_budget` (#252).
- Testers' memory samplers (`vm_stat`, `memory_pressure`, `kern.memorystatus_level`, `ioreg -c IOAccelerator` "In use system memory") and gpu-guard checks after each run (#79, #357, #8).
- MetalFX calibration suite (#381).
- FEX-Emu ASM tests through `victory-recomp`: 1,211 of 1,796 pass (#115, Hayyan612).

**Elsewhere:**
- 64bitMango/VIctory-macOS (Wine + D3DMetal): frame recorder/replayer with per-pass GPU times, shader variants compared, leave-one-pass-out costs (`docs/replay.md`) (#47). Its #481 is the BVH-builder all-or-none rule (#492).
- fxceless/victory-fork and cool_fox (Windows): `VICTORY_RECORD` replay; cool_fox `VICTORY_ASYNC_SUBMIT`, `VICTORY_JOIN_PARTS` (8 threads prepare submission parts, joined in order). victory-fork found two water-lighting programs cost about 15 ms a frame (#460, #461).
- ZigZagBoi1/ScarlettPort#64: host textures level by level. RX 9060 XT: 18.9 → 22.0 fps median, p90 92–160 → 75 ms, texture passes with no room 2,839 → 48 (#458).
- TaynanGT/Vice-Tay: "paired lanes" (one 32-lane host wave per wave64, 2x VALU), 29 programs by default (#376); uniformity proof (#4).
- Belobug/VIctory-Belobug-AMD: descriptor store-site patch (`VICTORY_PORT_DESCRIPTORS=1`, 15–16 ms/frame on an XTX) (#43); wave64 retry chain (#4).
- avatarmanz/VIctory-7900XTX `docs/findings.md` (#43, #46). halfwave50 input latch (#429/#431). OptiScaler, WickedEngine for MetalFX (#375).
- ScarlettMac Runtime Preview (Wine), 3.4 fps on an M5 Max (#446).
- Olima34's `wip/relay-eee76bf6` prototype (#258).

---

## 7. Speed ideas proposed but not tried (or only started)

| Idea | Proposed by | State |
|---|---|---|
| Encode a submission's parts on worker threads (separate CBs or `MTLParallelRenderCommandEncoder`), commit in order | Hayyan612 #461 (after cool_fox) | step 1 timing only (#487) |
| Native frame recorder and replayer, per-pass times, leave-one-out | 64bitMango #47, Hayyan612 #460 | step 1 per-pass timing only (#484) |
| Patch the title's descriptor store sites, sync only marked slots | 64bitMango #43, derz92 (port Belobug) | not started; needs a measurement and a game-bytes-free check |
| "Leave draws' tables to the draws": mirror only heap-indexed slots | 64bitMango #43 (avatarmanz) | not tried |
| Levels on demand / Metal sparse textures for mip-streamed textures | Hayyan612 #458 | measurement only (#496) |
| MetalFX temporal upscaling of the title's FSR, later `MTLFXFrameInterpolator` | Hayyan612 #375; wz11wz #381 | spike; the dispatch refuses until M2; no ffx calls seen in runs yet (#404) |
| Lower render size (`VICTORY_OUTPUT`, render scale, upscaler switches) | Ketan #437 | on the fork only |
| One host copy of each texture instead of two (sample title memory directly) | Olima34 #79 | parked by the maintainer until measured |
| Compute (GPU) detile and tile kernels instead of CPU | Olima34 #46; `docs/metal-backend.md` | not started |
| Hash and detile straight from the pool mapping, no copy | Olima34 #15 | partly tried, no gain under the lock |
| Keep the device "busy" with a tiny CB so residency isn't un-wired | lautarocherro #462 | claimed |
| Middle residency design: resident only what a CB's passes name, or cap host copies | maintainer #79 | "looking at it" |
| Purgeable host copies | Hayyan612 #294 | rejected (about 310 MiB qualify) |
| Paired lanes for multi-wave cross-lane shaders | gagarinyury #376 | not tried on Metal |
| Fail-fast pipeline compiles off the frame | maintainer #181, ShadyUnderLight | budget backstop merged (3a03e6ed) |
| Enlarge the "Building" pool | 64bitMango #42 | not tried natively |
| Input latch for play at low fps | marcus-4 #429/#431 | draft |

---

## 8. How the maintainer works, and what upstream will likely do

**Process (#338, #258, PR reviews):**
- The maintainer alone merges translator, GPU and Metal changes, locally, in batches. His bar: tests, Windows clippy, policy, a full corpus comparison ("0 regressed"), and at least one game run (usually 170–240 s headless, Series S) of the exact tree (#338, #326, #348, #359). Olima34 may merge docs, tools and CI only (#338). Olima34 paused his reviews and runs at 16:21 UTC on 27 Nov (#338).
- New behaviour stays **off by default** until several Macs have run it. Examples: #296 default 8 → 0; #301 budget off; #348 off; heap sets only on 32 GB and up.
- He holds PRs with ordering or race risks (#317, #301's lock gap, #80/#441) and PRs with corpus regressions (#271, #293, #302: about 500 or 29 shaders lost). He asks for game-run evidence and per-machine data.
- He does not merge giant branches. #437 is "a reference branch to split", and he asked for separate PRs from it.
- No screenshots in the tracker, counts and ids only.
- Experimental work goes to `preview/…` branches before main (#258).
- Main has not moved since `b998bb65` (16:25 UTC). The preview is 54 commits ahead.

**His stated direction:**
- "It is slow: about 1.3 frames per second in the world. **I am leaving speed alone until the picture is right.**" (#258, 2026-11-27 17:59).
- Focus now: darkness, broken geometry, missing objects and textures. Frame rate is listed last (#258).
- README: "Most of a frame goes to copying the textures the world streams in, and to memory pressure."
- The ROADMAP's perf section is stale. It still names `fix/fps-decay` and "fps falls from 15 to 7".

**Likely to land upstream in the next days without you (C), going by claims and open PRs:**
- Stability: the indirect-draw gate (#459), the fatal-fault stop hook (#358), fence rewind (#472), BVH builder never put off (#495), a fatal-signal log (#474).
- Correctness: depth twins (#439), multi-wave lockstep (#438, needs a corpus sweep), pixel SGPR layout (#451), VB/IB/blit page wrapping (#443), typed views (#497), the refusal-class PRs (#457, #466, #482), copy-back by default (#449).
- Measurement: `VICTORY_SUBMIT_TIMING` (#487), `VICTORY_PASS_TIMING` (#484), `VICTORY_TRACE_UNMAPPED_LEVELS` (#496), run-summary support (#500).
- Small speed: typed-view cache (#398, about 1%), scoped `useResources` (#405, only matters in `=0` mode, so not on 256 GB).
- Memory on 16–24 GB: #428, #469.

**Unlikely to come from upstream soon (C), so a fork must do it:**
- removing the global title lock from the submission path, or multi-threaded encode (only proposed, #461);
- descriptor remirror cost (251–263 ms/frame on Ketan's fork; the store-site patch is not started, #43);
- one texture copy instead of two, and GPU detiling;
- a native frame replayer (#460 step 2);
- MetalFX upscaling to cut GPU cost (spike only, #381);
- the arm64 recompile (paused, #21);
- the #456 freeze (unclaimed; title-side use after free whose host trigger is unknown; worst on fast Series X Macs).
