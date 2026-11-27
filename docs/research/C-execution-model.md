# C. Execution model: how the title's code and our host code should run to reach 33 ms a frame

Scope: branch `integration` (8de1cd37), upstream `main` (b998bb65), PR 115 (`refs/remotes/pr/115`, 4aae3061), `upstream/native/arm64-run` (b11a2f21). Read only; nothing was built or run. "Verified" means read in code, docs or GitHub at those commits. "Inferred" means my reasoning from that evidence. "Unknown" means I could not settle it from the repo.

---

## 0. Bottom line

- **Rosetta is not what makes the world run at 1 to 2 fps.** The measured frame is dominated by host *algorithms* holding one global lock (texture sync, descriptor remirror, encoding), and by fixed per-submission budgets that by themselves cost more than 100 ms a frame. Those costs would be the same, minus some constant factor, on a native arm64 host. Rosetta is a constant-factor tax on top: probably 1.2x to 2x on host Rust and Metal driver code (no A/B in the repo), plus about 370 ns of GS-swap syscalls per title-to-host crossing.
- **Once the algorithms are fixed, Rosetta becomes the next wall.** Every D3D12 command-list call (root constants, root views, tables, draws) is one bridge crossing *and* one acquisition of the global `TITLE` mutex. At world draw counts that is tens of thousands of crossings a frame, which works out to roughly 10 to 25 ms of a 33 ms budget in syscalls alone, serialised across the title's recording threads.
- **The arm64 recompile (PR 115) is real but immature.** It lifts all 440k functions, boots the title to its intro, presents frames and plays audio. It has **never reached the world**, its **runtime speed on title code has never been measured**, and it has a structural problem Rosetta does not have: an arm64 macOS process **cannot map below 4 GiB**, and the title asks for 32-bit memory.
- **There is a separate 30 fps ceiling that no execution model removes.** Our own frame clock ticks at the interval the title sets, and every observed rate (boot 28 to 30, menus about 30, intro 30) fits a 33.3 ms interval. Beating 30 fps needs a deliberate override (inferred; the value is only logged at run time).

Recommended order: (1) remove the host's algorithmic and lock costs under Rosetta, and measure the Rosetta factor directly; (2) remove per-call crossings (a lock-free recording fast path); (3) settle the frame-interval ceiling; (4) in parallel, keep PR 115 as a separate track until it reaches the world and has a measured speed, then decide. A split-process native GPU host (b) is last.

---

## 1. Today's execution model

### 1.1 The whole process is x86_64 under Rosetta (verified)

- Setup installs the `x86_64-apple-darwin` target and builds `cargo build --release --target x86_64-apple-darwin -p victory` (`tools/macos/native-setup.sh:47,56`). The launcher only ever looks for `<target_dir>/x86_64-apple-darwin/release/victory` (`tools/macos/native-binary.sh:49`). The setup refuses a Mac that cannot run x86_64 through Rosetta (`native-setup.sh:14,17`).
- `apps/victory/build.rs:6-12` links x86_64 macOS binaries with `-pagezero_size 0x1000`, so the low 4 GiB can be reserved for the title's 32-bit `XMemAlloc` memory.
- Everything that runs title code is behind `#[cfg(target_arch = "x86_64")]`: `bind`, `bridge`, `dump`, `run`, `teb`, `threadctl` (`crates/victory-loader/src/native/mod.rs:20-45`). On arm64 only `image`, `dll` and `seh` compile, and none of them can run title code (`docs/native-host.md:396`).
- So our Rust host, the Metal framework, the AGX user-space driver, libdispatch, objc and libSystem all run as Rosetta-translated x86_64 in this process. Metal calls are made on title threads (`docs/native-host.md:928`: `MTL_DEBUG_LAYER` overflows the title threads' stacks, "a Metal call on a title thread").

### 1.2 How title code calls host code, and back (verified)

**Imports.** Each import gets a 32-byte stub (`mov r10, target; mov r11, context; mov rax, bridge; jmp rax`; `docs/native-host.md:231`). The stub jumps to `victory_bridge_to_host` (`crates/victory-loader/src/native/bridge.rs:38-151`). That routine:
- saves `rbx, rdi, rsi, r12-r14` and `xmm6-xmm15`, which Windows x64 makes the callee keep and System V does not, and spills `rcx, rdx, r8, r9`;
- records `in_host` state in the TEB for the thread dump, and reads `rdtsc` when `VICTORY_PROFILE` marks the stub;
- **makes a syscall** `0x3000003` (`thread_fast_set_cthread_self`, `SET_GS_BASE`, `bridge.rs:36,83-86`) to set GS to the host TSD base it reads from `TEB+0x1F00`;
- maps the arguments onto System V (up to 12 integers) and calls the target;
- **makes a second syscall** to set GS back to the TEB, restores registers and returns (`bridge.rs:129-151`).

Functions with float arguments are written `extern "win64"` and go through `victory_bridge_win64` (`bridge.rs:152-233`), which swaps GS and nothing else. There are 205 such functions on `integration` (`git grep -c 'extern "win64"'`).

**Host to title.** `victory_call_win64` (`bridge.rs:234-300`) builds Windows shadow space and stack arguments, swaps GS to the TEB, calls, and swaps back. It nests (title, host, title). It is used for thread entries, TLS callbacks, `DllMain`, SEH handlers and every title callback (`docs/native-host.md:94,241`).

**Method tables (COM-style objects, including every D3D12 object).** `expose_object` replaces an HLE object's vtable word with a bridged copy: each slot becomes a bridge stub, and 64 spare slots answer `E_NOTIMPL` (`docs/native-host.md:93`; `bridge.rs:624-740`). `victory-gpu` objects get the same treatment through `object::set_bridge` (`docs/native-host.md:56`). So every `ID3D12GraphicsCommandList` method the title calls is a full crossing.

### 1.3 What a crossing costs (verified figures, inferred totals)

- The GS swap costs **about 190 ns per syscall, 370 ns per pair**, measured in a loop on an M5 Pro running macOS 27 (`docs/native-host.md:209,219`; `teb.rs:9-11`). On top of that come about 16 vector and 6 integer saves and restores, and the argument shuffle (not measured).
- The docs' own estimate: "At 370 ns a crossing, 100,000 host calls per frame cost about 37 ms" (`docs/native-host.md:221`). That line also assumes the title "calls the host mostly for `Sleep`, events, memory and the console API, not per draw". **That assumption is wrong for D3D12:** the command-list methods are host calls.
- Per-call locking (verified): every list method goes `glue::with_list` → `with_title` → `TITLE.lock()` (`crates/victory-gpu/src/native/glue.rs:28,59-60,64,158-170`). Examples are `root_constants`, `root_view`, `root_table` and `draw_indexed` (`glue.rs:2147-2170,1992-1994`). The same lock is held by `submit` while it applies texture uploads and encodes Metal passes (`glue.rs:175-235`). A 1 ms timer thread takes it to pump held work (`glue.rs:104-116`), and fence waits poll it every 200 µs (`glue.rs:281-294`).
- How many crossings a frame (inferred): one traced world frame had about 5,200 indirect executions, 960 to 1,140 dispatches and about 300 draws (`docs/native-host.md:1455`), plus 6,100 to 6,400 typed-view promotions a frame (`docs/native-host.md:1302-1306`). At about 4 to 10 list calls per draw or dispatch, that is **roughly 30,000 to 70,000 crossings a frame, or 11 to 26 ms of GS syscalls**, all taking one global mutex. Nobody has counted this; `VICTORY_PROFILE` (`docs/native-host.md:617`) can count it.

### 1.4 GS/TEB, TLS, SEH and vectored handlers (verified)

- **GS/TEB:** each thread has two GS bases, swapped at every crossing (`docs/native-host.md:204-223`). The host base is found by searching for the TSD array inside the pthread structure (`pthread_self()+0xE0` here). That offset is *not an API*: an earlier search took a stray word at `+0xB0` and crashed at thread exit (`docs/native-host.md:210`). This is fragile against any macOS or Rosetta change.
- **Static TLS:** each image gets its own `_tls_index`, and per-thread blocks are built from the TLS directory (`docs/native-host.md:225-227`). `TlsAlloc` slots live at `TEB+0x1480`. FLS is per host thread (`docs/native-host.md:148`).
- **SEH:** signal handlers for SIGSEGV, SIGBUS, SIGILL, SIGFPE and SIGTRAP run on the faulting thread. They tell title code from host code by `gs:[0x30]`, build a Windows `CONTEXT` and `EXCEPTION_RECORD`, and redirect to `victory_exception_entry`. From there the vectored handlers run, then a `.pdata` walk with our own `__C_specific_handler` and `RtlUnwindEx`, then the unhandled filter (`docs/native-host.md:283`; `crates/victory-loader/src/native/seh/signal.rs:1-40`). C++ uses the title's own `msvcp140` and `vcruntime140`. A fault in host code is not dispatched.
- **Vectored handlers** are ours, run in `dispatch`.

### 1.5 What is slow or fragile because of Rosetta (verified unless marked)

| Issue | Evidence |
|---|---|
| A masked AVX2 store (`vpmaskmovd/q`, `vmaskmovps`) or a `vcvtps2ph` store that faults part way **hangs Rosetta** ("unexpectedly need to EmulateForward"). Fault-based write tracking is therefore off, and `masked.rs` patches the 1,130 masked stores (opt-in) | `docs/macos.md:135-145`; `crates/victory-loader/src/masked.rs:4-5,32` |
| Enlarging a stack frame in `PresentX`'s call chain crashed the title under Rosetta with the same error; trace helpers are `#[inline(never)]` to avoid it | `docs/native-host.md:878` |
| Instructions Rosetta does not implement, emulated through SIGILL: `clwb`/`clflushopt` (whole flush loops skipped in one signal, because the title flushes megabytes a line at a time), `clzero`, `monitorx`/`mwaitx`, SSE4a `insertq`/`extrq` (used once the world loads). Each costs a signal round trip; how often per frame is unknown | `docs/native-host.md:648`; `seh/signal.rs:130,161,218,301,333` |
| Rosetta deviates from the Intel SDM: `vptest` leaves PF=1, `cmpxchg` flag order, `vpsllvq`/`vpsrlvq` truncate the count to 32 bits. Found by the recompiler's differential tests | `pr/115:docs/recompiler.md:300`; Hayyan612's comment on PR 115 |
| ADX (`adcx`/`adox`) raises SIGILL under Rosetta. Whether the title uses it is unknown (not in the instruction census) | `pr/115:docs/recompiler.md:292,305` |
| Rosetta reports 4 KiB pages while the kernel uses 16 KiB. No-copy `MTLBuffer` wraps must be 16 KiB aligned; tests size arenas around it | `docs/native-host.md:255`; `crates/victory-platform/src/macos/mem.rs:99,416` |
| AVX/AVX2 are supported by Rosetta (macOS 15 and later), but 256-bit ops are translated (inferred: as pairs of 128-bit NEON ops). blake3's AVX2 path ran at **0.45 GB/s "emulated"** | `docs/macos.md:73`; `crates/victory-gpu/src/texture.rs:645-647` |
| `victory-gpu`'s tests crash when built x86_64 under Rosetta, so the GPU host is only tested native, not in the configuration we ship | `AGENTS.md:31` |
| Memory ordering: Rosetta runs translated threads in Apple's hardware TSO mode, so the title's x86 ordering is exact. This is Rosetta's main correctness advantage over the recompile (see 3.6) | `pr/115:docs/recompiler.md:106,122` |
| Timing: QPC is a host call (`host_posix.rs:102-106` → `victory_gpu::clock::counter`, 1 GHz from `Instant`; `clock.rs:38-51`), so each one is a crossing. Title `rdtsc` (11 sites with `cpuid`/`xgetbv`) runs in Rosetta's own `rdtsc` | `pr/115:docs/recompiler.md:46` |

---

## 2. What Rosetta costs us

### 2.1 Every piece of evidence in the repo

| Figure | Arch | Source |
|---|---|---|
| GS swap: 190 ns per call, 370 ns per pair | x86_64 under Rosetta (M5 Pro) | `docs/native-host.md:209` |
| Typed buffer view: 1.58 to 1.64 µs made fresh, 0.44 to 0.48 µs from the cache (`typed_view_cost`); about 7 ms of a world frame at 6,100 to 6,400 a frame | "under Rosetta (x86_64)"; **no arm64 number recorded**, although the benchmark builds on both (`crates/victory-metal/src/gfx.rs:4767-4800`) | `docs/native-host.md:1306` |
| blake3 hashing at 0.45 GB/s, "30-250 ms per frame" | Wine on Rosetta | `crates/victory-gpu/src/texture.rs:645-647`, `:65` |
| `WHOLE_BUDGET` of 8 MiB a submission is "about 5 ms of one thread under Rosetta", about 1.6 GB/s for read, hash and detile | Rosetta | `crates/victory-gpu/src/native/textures.rs:909-913` |
| A failed 4 KiB read costs about 30 µs (a fault) | Wine on Rosetta | `crates/victory-gpu/src/host.rs:2704-2708` |
| Metal submit-to-complete latency: 9.7 to 14 µs for an empty command buffer, 0.35 ms a frame of overhead for 35 submissions | **native arm64 only** | `docs/metal-backend.md:213-226` |
| XOR detile, 2048x2048: about 1.3 ms at 4 B/element | arch not stated | `docs/native-host.md:972` |
| Shader corpus convert: 522 s on 8 threads | native arm64 | `docs/metal-backend.md:240` |
| `mach_vm_read_overwrite` on 6 threads reads about twice as fast as on 1 (kernel-bound, so Rosetta does not apply) | Rosetta process | `docs/native-host.md:974` |

**No measurement in the repo compares the same host workload built x86_64 and arm64.** The cheapest one to run is `cargo test -p victory-metal --release --lib typed_view_cost -- --ignored --nocapture` on both targets (`gfx.rs:4767-4769`). The `texture::xor_tests` detile benchmarks and `long_resource_heap_cost_benchmark` (commit b3834d5a) could be run the same way. Outside the repo (general knowledge, not checked here), Rosetta 2 is commonly quoted at about 70 to 80% of native for scalar code, and worse for 256-bit AVX and for JIT-hostile patterns. Kernel time (syscalls, `mach_vm_*`, the GPU itself) is not translated.

### 2.2 Which host work is hot per frame (verified from docs)

Everything below runs translated, on title threads, and mostly under `TITLE`:

1. **Texture sync** (`docs/native-host.md:963-975`). In one second of world, 45 submissions read 1,670 textures and 840 MiB (0.41 s off the lock on up to 6 threads: 0.5 s reading, 0.44 s hashing, 0.24 s detiling), plus 28 ms probing hot textures, 81 ms probing blank ones and 94 ms uploading under the lock. The per-submission probe budgets "at 30 submissions a frame is over 100 ms a frame" (`:974`), which is a ceiling in its own right. Hashing and detiling are CPU-bound Rust, so they pay the Rosetta factor. The reads are kernel calls, so they do not.
2. **Descriptor remirror** (`NativeHost::remirror_tables`, `crates/victory-gpu/src/native/host.rs:1659`). The title rewrites about 40,000 descriptor records a frame with plain stores (`docs/ROADMAP.md:30`). They are compared and re-mirrored at encode, and typed views are re-promoted (6,100 to 6,400 `MTLTexture`s a frame before the cache; `docs/native-host.md:1302-1306`).
3. **Metal encoding** in `submit_synced` under `TITLE` (`glue.rs:212-235`), through the translated Metal framework and driver.
4. **The crossings and the global lock** for every list call (1.3 above).
5. `VICTORY_PROFILE` showed slots `0x118`, `0x428` and `0xc0` at about 150 ms each, "a lock someone else holds (here the native host's `TITLE` lock, held by `sync_textures`)" (`docs/native-host.md:617`). The title's threads are waiting on us.

### 2.3 Can host code run natively while the title runs translated, today? (verified: no)

- No. It is one x86_64 process, and nothing in the repo starts an arm64 helper. Rosetta offers no public way to load arm64 code into an x86_64 process (general knowledge). The only arm64 code is the separate test tools and the `victory-metal` probe binary (`crates/victory-metal/src/main.rs:6,27` runs x86_64 only for the DXC dylib).
- **What would make a helper possible (verified building blocks):** every title GPU memory pool is one Mach memory entry (`mach_make_memory_entry_64`) with a send right (`PoolInfo::memory_entry`, `docs/native-host.md:253,262`), and the GPU host works in pool-offset space ("`base` is not itself a title address: the GPU address of a page is its title address, translated through the table", `:265`). A second process could map the same pools and wrap them as no-copy `MTLBuffer`s. PR 115 also makes more title memory pool-backed (`back_uncovered_with_pools`, `pr/115:crates/victory-hle/src/modules/xmem_physical.rs`). See option (b) in section 5.

---

## 3. The arm64 recompile in depth (PR 115 and `native/arm64-run`)

### 3.1 State and provenance (verified)

- PR 115 is by thebcd69, opened 2026-11-26. It is OPEN with 100 commits, +15,960/−1,481 lines in the PR stat, and 157 files changed against its merge base 3fd73fd5. It is 76 commits ahead of `upstream/main` and **864 behind** it, and `integration` is 964 commits past the PR.
- New crates: `crates/victory-recomp` (lifter, analysis and C runtime) and `crates/victory-rt` (arm64 host glue). Design notes: `pr/115:docs/recompiler.md` (354 lines).
- Review state (`gh pr view 115 --comments`): the owner asked for main to be merged again (then "137 commits behind"), the page-table change split into its own PR, the HLE tests rechecked, and the recompiler split from the runtime changes. None of it is done. Hayyan612 ran FEX-Emu's x86 ASM tests through the lifter: **1,211 of 1,796 eligible pass**. He fixed a 32-bit `cmpxchg` bug, SSE4a, and MXCSR/`ldmxcsr`, which was ignored before. Gaps remain: no AF flag, `loope`/`loopne` never end, 16-bit stack ops push 8 bytes, and a locked RMW across 16 bytes raises SIGBUS. Those fixes are on his fork, not in the PR.
- Issue #21 (owner): "Paused on purpose: Rosetta is the main path… Low priority until the game is playable under Rosetta."

### 3.2 Design (verified, `pr/115:docs/recompiler.md`)

- **Title census** (`:19-53`): 299,257 `.pdata` entries plus 104,873 functions found by discovery, 403,953 in all (440,157 in the later lift, #446). 22.4M instructions, almost all VEX: 2.84M AVX, 245k ymm, 200k FMA. 51k `lock`-prefixed instructions, 53k GS accesses, **no x87, no AVX-512, no writable executable section, and no imports of `VirtualProtect` or `FlushInstructionCache`** (no JIT).
- **Output** (`:57-69`): one C function `void f_<rva>(Cpu *c)` per guest function, compiled by clang. Guest registers are C locals, loaded at entry and **spilled to `Cpu` around every call and return**. The guest stack is real memory with real return addresses, which keeps unwinding faithful. Guest pointers are host pointers: the image is mapped at `IMG` and relocated. ymm registers are two 128-bit halves (`:313`). EFLAGS are lazy (`:95-99`; AF is not modelled).
- **Indirect calls and jumps** (`:84-93,200-201`; `pr/115:crates/victory-recomp/src/rt_host.c:187-205`): `rt_dispatch` scans the images in order, then looks the address up in an open-addressing hash table of function starts. An address outside every image is an import thunk; anything else goes to `rt_unresolved`, which logs it and calls a pluggable fallback, else aborts. **No interpreter fallback exists**, so a missed target is fatal.
- **Jump tables:** recognised at `jmp reg` from a rip-relative `lea`, a scaled load and `add`, with the size from the range check. MSVC two-level byte tables, tables of 64-bit addresses and inner entries were added in this PR (PR body). 3,434 tables in the exe. An untabled `jmp reg` is a tail call through the dispatcher (6,488 sites per #21), which is fatal if it is really a switch.
- **TLS and TEB:** `gs:[off]` becomes `c->gs_base + off` (`rt.h` `Cpu.gs_base`). The TEB layout is `native::teb`'s, and `teb.rs` is made arch-neutral with a 16 MiB guest stack (`recompiler.md:179,250`). **No GS swap.**
- **Windows ABI to HLE** (`rt_host.c:120-161`): an import thunk marshals `rcx, rdx, r8, r9` / `xmm0-3` and stack slots to AAPCS64 from a **signature string** generated by `victory-hle/build.rs`. That build script reads every `extern "system"`/`"efiapi"` declaration into `abi::SIGS`, and `fn_addr!` records the signature (`recompiler.md:248-249`). HLE functions with float arguments change from `extern "win64"` to **`extern "efiapi"`**, which is the Windows x64 ABI on x86_64 and the C ABI on aarch64, so one declaration serves both (`:248`). Method-table slots have no names, so they are called as **sixteen integers** by default (`:258`); the two slots with a float by value are noted by hand. The cost of a call is a table lookup and a marshal: no syscalls, no lock.
- **SEH and C++** (`:232-279`): functions with handlers (596 of about 299k) get a `setjmp` frame record and landing-pad re-entry. Faults are mapped from the host PC to the lifted function symbol, with state exact only at function granularity except in handler-bearing functions. `__C_specific_handler` and FH3 come from `FuncInfo`. FH4 is parsed "written from memory… no MSVC FH4 binary to check against" (`:272`). Continue-execution works only in functions that have landing pads; anywhere else it traps (`:275`).
- **Memory order** (`:101-141`): no public macOS API turns on hardware TSO for a native process (none found, none tried privately). The shipped flag `-DRT_TSO` turns every non-stack, non-GS access into `ldar`/`stlr`. Litmus tests show 0 forbidden outcomes. Micro-benchmarks: copy loop 2.4x slower (clang stops vectorising it), pointer chase and store stream unchanged, stack untouched. **"Not measured: whole-title speed (not run)."** `rep` string ops and the masked-move helpers stay unordered even under `RT_TSO` (`:114`).
- **CPUID** reports a Zen 2 console CPU; `rdtsc` is `CLOCK_UPTIME_RAW` in ns (`:205`).

### 3.3 What works and where it stops (verified)

- PR body: the title boots, reads its packs through DirectStorage, translates shaders ahead and "presents the intro at 30 fps", on an M5 Max.
- Issue #446 (xarvel-temp, arm64 build of 4aae306): 440,157 functions, 440,156 lifted, 1 stubbed, 279 units, plus all 16 title DLLs each as its own dylib. The exe maps at its preferred base `0x140000000`, and DLLs bind with `missing=0`. Audio plays, frames reach 1,307, but the frame line reads `frame=1024 draws=3556 drawn=0 dispatches=513 dispatched=0`, the same "nothing drawn" state as the x86 host at that commit. **No arm64 run reached the world.** (The DirectStorage stall in that issue was later retracted by its author as a misread diagnostic.)
- The older branch stopped at PresentX frames 1 to 4 on a missing jump-table case (`recompiler.md:348-354`; #21).
- The remaining blockers listed in the doc (`:279`): the real `vcruntime140`/`msvcp140` C++ path has not been checked end to end against real binaries, FH4 is unverified, on-demand `LoadLibrary` of a lifted DLL is missing, and so is `GetThreadContext` on arm64 (`:251`).

### 3.4 Build time and scaling to 36 cores (verified figures, inferred projection)

- The lift takes 1.5 s on 18 cores. Output is 1.66 GB of C in 265 units of about 6 MB, 17 times the size of `.text` (`recompiler.md:319`).
- With `-mllvm -disable-machine-sink` (MachineSink was superlinear, with units running over 30 minutes) and `-enable-misched=false` (which took an 11 MB unit from more than 13 minutes to 95 s): **about 25 minutes wall on 18 cores at 16 jobs, about 8 CPU-hours**. Peak RSS is 3.0 to 3.7 GB per clang, and objects total about 1.2 GB (`:321-329,354`). ROADMAP gives about 80 minutes at 6 jobs (`docs/ROADMAP.md:51`).
- **M5 Ultra projection (inferred):** 8 CPU-hours over about 30 to 34 effective jobs is about 15 minutes, plus the longest unit's tail (95 to 350 s), so **about 15 to 20 minutes for a cold full build**. At 3.7 GB × 34 jobs ≈ 126 GB the memory fits in 256 GB. Incremental: `lift-split` rewrites only changed files (`write_if_changed`), but **any change to `rt.h` rebuilds everything** (`:329,353`). Link: `-dynamiclib -Wl,-undefined,dynamic_lookup` per image (PR body). Link time and ThinLTO were not measured.
- The lifted C is derived from the game. It must live outside the repo and never be committed or uploaded (AGENTS.md hard rules). The CI policy check would not see it if it stays outside the tree.

### 3.5 How it is tested (verified)

`cargo test -p victory-recomp` runs on macOS with clang and Rosetta (`recompiler.md:283-310`):
- `e2e`: a test PE run natively and lifted, with byte-identical output;
- `diff`, `diff_vex`, `diff_bits`, `diff_legacy`, `diff_forms`: about 3,000 snippets × 300 random inputs, compared with x86 bytes running under Rosetta as the oracle (Rosetta's own SDM deviations are masked);
- `kat` (AES, CLMUL, SSE4a, ADX), which Rosetta cannot run;
- `litmus` (MP, SB, LB, IRIW);
- `victory-rt/tests/*`: SEH, C++, multiple DLLs, HLE, slots, imports.

PR body: victory-recomp 13/13 lib tests, victory-shader 235/235, victory-hle 233/235 (the owner says the 2 failures do not happen on main). Not tested: whole-title differential execution, threads under load, and real `vcruntime` C++.

### 3.6 Page size and address-space constraints (verified unless marked)

- **4 KiB pages and 64 KiB granularity.** `host_posix::VirtualAlloc` reserves 64 KiB granules on 64 KiB boundaries on both hosts, reserving an extra granule and trimming the ends (`docs/native-host.md:188,399`). Physical pages are 64 KiB slices of a pool, and `XMemMapPhysicalPages` accepts only 64 KiB-aligned addresses (`xmem_physical.rs:4-17,891`; `docs/native-host.md:266`). Pool bases and no-copy wraps are 16 KiB aligned on both (`:255,262`). On arm64 (16 KiB pages) commits and protections round to 16 KiB (`xmem_posix.rs:162,230`). That is fine because the title does not import `VirtualProtect` (`recompiler.md:51`), and lifted code keeps the image read-write without applying section protections (`pr/115:apps/victory/src/native_arch.rs`, `bind`). Under Rosetta `getpagesize()` is 4 KiB but the kernel page is 16 KiB; all mapping already aligns to 16 KiB. **Neither route depends on 4 KiB protection granularity today.** A residual risk on arm64: anything the title protects or decommits at 4 KiB granularity through another API (the XMem protect flags) is rounded to 16 KiB. No such case is reported.
- **The low 4 GiB (the real difference).** On x86_64 the low 4 GiB is reachable thanks to `-pagezero_size 0x1000` (`apps/victory/build.rs`). On arm64, PR 115's `address_range` reads: "An arm64 macOS process cannot map below 4 GiB (its `__PAGEZERO` is that size and the kernel insists): the request is served from above, and **a title that keeps the address in 32 bits fails where it truncates it**" (`pr/115:crates/victory-hle/src/modules/xmem.rs:91-93`). The title does allocate 32-bit memory (`XMemAllocDefault` with `ALLOC_32BIT` → `GRAPHICS | ADDRESS_32BIT`; `crates/victory-hle/src/modules/xmem.rs:314-321`), and its GPU-facing descriptor heap and table addresses are 32-bit (`crates/victory-shader/src/native.rs` `RootType::Table/ResourceHeap/SamplerHeap`; `docs/native-host.md:837`). Whether the title's CPU code truncates such pointers is **unknown**. If it does, the arm64 route needs pointer rebasing in the lifter or host-side reconstruction of the high bits for GPU addresses. This is a correctness risk with no counterpart under Rosetta.
- The preferred base `0x180000000` of the DLLs is the arm64 dyld shared cache, so DLLs are relocated (`recompiler.md:256`). The exe's `0x140000000` maps (#446).

### 3.7 Bringing PR 115 onto `integration` (verified with a simulated merge, written to no ref or index)

I ran `git merge-tree <base> integration pr/115` in its old trivial mode, which prints the result and writes nothing to the working tree, index or refs. Merge base: 3fd73fd5. **33 files have textual conflicts, 95 conflict hunks in all.** The worst:

| File | Hunks |
|---|---|
| `crates/victory-gpu/src/native/host.rs` | 20 |
| `crates/victory-metal/src/gfx.rs` | 12 |
| `crates/victory-gpu/src/native/textures.rs` | 8 |
| `crates/victory-shader/src/emit/lower.rs` | 6 |
| `crates/victory-gpu/src/native/list.rs` | 5 |
| `victory-metal` `metal.rs`, `tests/resources.rs`; `host_posix/wasapi.rs`, `wasapi/spatial.rs` | 3 each |
| `native/run.rs`, `xmem_posix.rs`, `ucrt/math.rs`, `host_posix.rs`, `native/title.rs`, `native/tests.rs`, `native/addr.rs`, `apps/victory/src/main.rs` | 2 each |

Fourteen more files have 1 hunk each, including `seh/dispatch.rs`, `seh/mod.rs`, `glue.rs`, `system.rs`, `xaudio2.rs`, `gameinput.rs` and the backend traits.

On top of the textual conflicts there are **semantic ones**: `integration` added 5 new `extern "win64"` functions (200 → 205) and 26 new `target_arch = "x86_64"` gates (59 → 85) since the merge base. Every one of them must be converted to `efiapi` and given a signature, or ported, before aarch64 builds. `integration` is 62,478 insertions away from the base in 221 files.

Most of the PR's GPU-host hunks (`host.rs`, `memory.rs` "page tables kept current in place", `textures.rs` reverts) are Rosetta-era performance work that main has since redone differently (Hayyan612: main fixed the retired-table read in 1c6bee8f). **Recommended approach (inferred):** do not merge PR 115 as a whole. Cherry-pick in three layers: (1) `victory-recomp` and `victory-rt` (new crates, no conflicts); (2) the ABI layer (`efiapi`, `abi.rs`, the `build.rs` signature generator, `title::arm64`, `native::guest`, `native_arch.rs`, the arch gates); (3) drop or redo the GPU-host and shader changes against `integration`. Layer 2 is mechanical but touches about 200 functions, many of them in the 33 conflicting files.

**Cost of keeping it alive (inferred):** upstream moved about 860 commits in about 2 days. Each new HLE function with a float argument, each new `global_asm!` or x86-only gate, and each new method-table slot with a float is a silent arm64 break that x86 CI does not catch. CI is Windows-only (AGENTS.md), so it would need an `aarch64-apple-darwin` build check on our side. Upstream gives the recompile low priority (#21), so expect to own it.

---

## 4. The title's own threads and pacing

### 4.1 Threads (partly known)

- **Verified roles:** a main thread (a boot loop of `Sleep(33)` plus a 100 ms semaphore wait; `docs/native-host.md:888,895`), a **render thread** (it made about 210 compute pipelines one after another on a cold first world frame, `:445`, and runs the `clwb` loops, `:895`), many waiting threads (`WaitForSingleObject` 70k calls in 18 s "over many threads", `:901`), and DirectStorage polling with `Sleep(1)` (`:902`). Host-side threads: DirectStorage workers (one per available core: 18 on an M5 Max, `dstorage.rs:608`), `shader-prewarm` (the performance cores minus two, `:450`), up to 6 texture-sync readers (`docs/native-host.md:966`), the 1 ms host timer (`glue.rs:104`), a 2 ms held-work timer (`queue.rs:276-281`), drawable workers, audio and the AppKit main thread. #446 sampled **102 threads** in an arm64 run.
- **Unknown:** how many threads the title's job system creates and how it sizes itself. Our HLE reports the **host's** core count (`available_parallelism`) to `GetSystemInfo` and `GetLogicalProcessorInformation` (`host_posix/system.rs:791-860`), so on an M5 Ultra the title sees about 36 processors where a console gives 7 to 8. `SetThreadPriority`, `SetThreadAffinityMask` and `SetThreadIdealProcessorEx` are no-ops (`system.rs:949,957,992`), so QoS and core placement are macOS's choice.

### 4.2 How time reaches the title (verified)

- QPC is 1 GHz from `Instant` since process start, and `VICTORY_CLOCK_SLOW` scales it (`crates/victory-gpu/src/clock.rs:11-51`). `GetTickCount` derives from it (`host_posix.rs:108-114`). `Sleep` is `std::thread::sleep` (`host_posix.rs:116`), with no Windows 15.6 ms quantum. `SwitchToThread` is `yield_now` (`sync.rs:405`). Under the recompile, `rdtsc` is `CLOCK_UPTIME_RAW` in ns (`rt_host.c:312`).
- **Frame pacing is ours** (`crates/victory-gpu/src/frame.rs`). `set_interval` takes the title's frame length (0 → 16,667 µs; `:42-69`). `wait` ticks on absolute multiples of it (`:106-176`). The title "polls the origin with 'token on time-out'… and is paced by a blocking wait for the flip before each present" (`:5-7`). A late wait returns at once, so a slow frame is not penalised further. The present layer has `displaySyncEnabled = false` (`crates/victory-metal/src/present.rs:213-222`). `GetFrameStatistics` answers with "now" (`frame.rs:201-240`).
- **Inferred 30 fps ceiling:** boot about 28 to 30 fps, menus about 30, intro 30 (README:16,31,68; PR body). That fits a 33,333 µs interval from the title. The actual value is only logged at run time ("frame interval", `frame.rs:56`), and I found no log. If it is 33.3 ms, **no execution model will exceed 30 fps** unless the host overrides `set_interval`, and whether the game's simulation tolerates a shorter interval is unknown.

### 4.3 The watchdog (verified)

- The watchdog fires after a frame stalls for about 30 s: a deliberate null write at `image+0x23cf683`, then a fault (`docs/ROADMAP.md:14`). There is a separate init watchdog whose pause flag `VICTORY_HOLD_BYTE` can hold (`docs/native-host.md:629`). At 1 to 2 fps it does not fire; stalls of tens of seconds (inline shader translation) did.

### 4.4 Host-bound or title-bound at low frame rates

- **Verified host-bound evidence:** `VICTORY_PROFILE` shows title calls of about 150 ms each, waiting on `TITLE` held by `sync_textures` (`docs/native-host.md:617`). Taking the texture reads off the lock raised world fps from 0.38 to 1.17 to 1.73 (`:973`). The frame is host-bound.
- **Unknown:** the title's own CPU time per world frame under Rosetta. Nothing measures title time apart from host time. Thread CPU time minus `VICTORY_PROFILE` totals would give it. One external hint: the Wine/D3DMetal route renders the world at a median 3.4 fps on an M5 Max (#446). That is a different host with a different GPU path, so it does not isolate the title.

### 4.5 What in the HLE layer can cap the frame rate (verified)

1. The frame clock (4.2): a hard cap at the title's interval.
2. Texture-probe budgets of 2 ms + 2 ms per submission, at least 32 textures each; "at 30 submissions a frame is over 100 ms a frame" (`docs/native-host.md:974`).
3. The pipeline budget: once spent, `compile_wait` waits 20 ms per pipeline (`glue.rs:1059-1066`).
4. The global `TITLE` lock taken by every list call, by submit, by the 1 ms timer (`glue.rs:104-116`) and by fence polling (`glue.rs:281-294`).
5. GPU fence waits are kept on the CPU until completion is observed, which can add about 1 ms per dependent wait (`docs/native-host.md:896`).
6. Submissions are serialised by `ORDER` (`glue.rs:181-182`).
7. Not caps: `Sleep` (real time), vsync (off) and drawable acquisition (on a worker, outside the lock).

---

## 5. Options and recommendation

Target: 33 ms a frame (more than 30 fps) on one M5 Ultra. Today's world frame is 500 to 1,000 ms.

### (a) Stay under Rosetta and optimise the host

- **Gain (inferred):** large. The measured costs are algorithmic and serialised: over 100 ms a frame of probe budgets, 840 MiB/s of texture reads and hashing, 40k descriptor records a frame re-checked, 6k texture objects a frame, and a global lock that every recording thread waits on. Fixing these (write-tracking instead of probing, patching the descriptor store sites (#43), per-list recording without `TITLE`, `Arc` instead of `Rc` so lists can record in parallel, encoding off the title's threads) could plausibly take the frame from about 600 ms to tens of ms. Then the floors appear: the crossing tax (10 to 25 ms a frame, inferred) and a 1.2x to 2x factor on whatever host CPU work remains. **Reaching 33 ms under Rosetta needs both the algorithmic fixes and a crossing fix:**
  - an assembly fast path that writes list commands into a per-list buffer with **no GS swap and no lock**. That code must not touch the host's TLS or malloc, so it has to be hand-written, which is fragile but bounded;
  - inlined TEB-only calls (`docs/native-host.md:221,314` already plans these).
- **Cost:** medium. It is all work the upstream also wants, so it merges.
- **Risk:** low to medium. The Rosetta-specific hazards in 1.5 remain, and the host_tsd offset is not an API.

### (b) Title under Rosetta, GPU host in a native arm64 process sharing the title's memory

- **Feasibility (verified building blocks, inferred design):** pools are Mach memory entries and the GPU host addresses memory through the pool table, so a helper can map the same physical pages. Descriptor heaps, command-list records and fence words would all have to be in shared memory. PR 115's `back_uncovered_with_pools` helps. Synchronous D3D12 calls that return values (resource creation, fence polls, `GetFrameStatistics`) need IPC round trips of about 5 to 20 µs each (Mach message, general knowledge), so the title side must batch. Presentation would go through IOSurface or a shared `CAMetalLayer` context, and fences through `MTLSharedEvent` handles across processes.
- **Gain:** removes the Rosetta factor only from the GPU host. It does nothing for title code or HLE crossings (the x86 side still swaps GS to write the ring), and it adds IPC.
- **Cost:** very high. It means splitting the 30,000-line `native` module in two, a new failure surface (two processes, ordering of shared memory between a TSO writer and a weak-order reader, mitigated because sync is via fences), and debugging tools that do not cross processes.
- **Risk:** high. Nobody has prototyped it. It is only worth it if, after (a), the remaining host CPU work is proven to be dominated by the Rosetta factor and (c) is blocked.

### (c) Adopt the arm64 recompile, so everything is native

- **Gain:**
  - all host work native, with no GS syscalls and a cheap import marshal (`rt_host.c:120-161`);
  - no SIGILL emulation (`clwb` and the rest lift to no-ops or code);
  - none of the masked-store hazards;
  - Metal native;
  - the title's own code: **unknown**. The C model spills at every call, `RT_TSO` makes every shared access `ldar`/`stlr` (2.4x on a vectorisable loop), and 256-bit ops become two NEON halves. Rosetta has the same NEON width plus hardware TSO for free. It is entirely possible that lifted title code is *not* faster than Rosetta, and nobody has measured it.
- **Cost:**
  - a 33-file, 95-hunk port plus about 30 new semantic breaks (3.7);
  - a 15 to 20 minute full build on the Ultra and full rebuilds for runtime-header changes;
  - continuous upkeep against a fast upstream that gives this route low priority;
  - known lifter gaps (FEX 1,211/1,796, AF, `loope`, FH4 unverified, no interpreter fallback).
- **Risk:** high. It has never reached the world; it depends on a lifter that has fewer users than Rosetta; and the 4 GiB truncation is structural (3.6). It does still fix the algorithmic host problems in (a) *only by the Rosetta factor*. The algorithmic fixes are needed in either case.

### (d) Other options found

1. **Override the frame interval.** Add a `VICTORY_*` switch (off by default) that replaces the title's `set_interval` length, and find out whether the simulation runs correctly at 16.7 ms. Without it every option above tops out at 30 fps (inferred, 4.2).
2. **Measure before choosing.** Run `typed_view_cost`, the detile and hash benchmarks, and a synthetic "encode N draws" Metal benchmark on both `x86_64-apple-darwin` and `aarch64-apple-darwin`. That gives the real Rosetta factor for *our* hot code in an afternoon, with no game.
3. **Count crossings.** A `VICTORY_PROFILE` world run gives calls per frame by slot, which turns the 10 to 25 ms crossing estimate into a number.
4. **Selective native code via the recompiler's runtime, without full adoption:** not possible within an x86_64 process (no mixed-arch loading), so this does not exist as a middle path.
5. **Tell the title fewer cores** (report about 8 in `GetSystemInfo`) if its job system over-subscribes 36. Unknown whether it helps; test after (a).

### Recommendation for a single M5 Ultra, in order

1. **(a), algorithmic host fixes, under Rosetta:** remove the per-submission probe budgets and whole-texture re-reads, take the descriptor remirror off the per-draw path (#43), and remove `TITLE` from list recording so lists record in parallel. This is where 1 to 2 fps becomes 10+ fps. It is needed in every option and merges upstream.
2. **(d)(2) and (d)(3):** measure the Rosetta factor on our hot code, and count crossings per frame. Decide steps 4 and 5 on numbers, not guesses.
3. **(d)(1):** confirm the title's frame interval and add an override switch. Otherwise more than 30 fps cannot be had.
4. **(a), crossing fast path:** assembly recording stubs with no GS swap and no lock for the 10 or so hottest list methods, plus inlined TEB-only calls.
5. **(c) as a parallel track on its own branch:** cherry-pick the recompiler and ABI layers (not the GPU-host hunks), add an arm64 build check, and get one arm64 run to the world with a frame-time comparison against Rosetta, checking for the 4 GiB truncation. Adopt it as the main route only if it reaches the world *and* is measurably faster on the world frame. On the Ultra a full rebuild is about 15 to 20 minutes, which is affordable.
6. **(b) only if** step 2 shows the GPU host's CPU work dominated by the Rosetta factor after step 1 *and* step 5 is blocked (for example by 32-bit pointer truncation).

---

## 6. What I could not determine

- The title's frame interval (only logged at run time; no logs on the machine).
- Crossings per world frame and the share of frame time in GS syscalls.
- Any same-workload x86_64 versus arm64 timing of our host code.
- The lifted title's runtime speed relative to Rosetta (never measured, by the doc's own admission).
- The title's job-thread count, how it sizes itself from the processor count, and its CPU time per world frame.
- Whether the title truncates 32-bit `XMemAlloc` addresses on the CPU side (which decides the severity of the arm64 4 GiB limit).
- How often the SIGILL-emulated instructions run per world frame.
- Whether macOS 27 offers any public way to give a native process hardware TSO (the repo found none; I did not search beyond it).
