# G. How other emulators and translation layers solved our seven problems

Research date: 2026-11-27. Read-only. Repositories were cloned shallowly into scratchpad `ext2/` and read, never built or run.

**Legend.** `repo@commit:path` is a file in a repository at the commit named below. **[inferred]** marks my own reasoning, not a claim made by a source. **[unverified]** marks a claim that comes only from a secondary source or that I could not check.

## Sources and licences (can we use the code under GPL-3.0?)

| Project | Commit read | Licence | Usable in a GPL-3.0 tree? |
|---|---|---|---|
| shadPS4 (PS4) — github.com/shadps4-emu/shadPS4 | `e94b9798bc52` (2026-11-28) | GPL-2.0-or-later (SPDX headers, `LICENSES/`) | **Yes** |
| Xenia (Xbox 360) — github.com/xenia-project/xenia | `95a5c3ee250f` (2026-02-18) | BSD-3-Clause (`LICENSE`) | **Yes** (keep the notice) |
| RPCS3 (PS3) — github.com/RPCS3/rpcs3 | `0ca5eb0efe50` (2026-11-25) | **GPL-2.0-only** for most files (`README.md`, "License") | **No.** GPL-2.0-only cannot be combined with GPL-3.0, so ideas only |
| vkd3d-proton — github.com/HansKristian-Work/vkd3d-proton | `71cae091b065` (2026-11-25) | LGPL-2.1 (`LICENSE`) | **Yes** (LGPL-2.1 §3 allows conversion to GPL) |
| DXVK — github.com/doitsujin/dxvk | `1011dd97474a` (2026-11-26) | zlib (`LICENSE`) | **Yes** |
| DXMT — github.com/3Shain/dxmt | `faa73e4a0686` (2026-11-24) | LGPL-2.1-or-later (`LICENSE`, `COPYING.LIB`) | **Yes.** Its `AGENTS.md` forbids AI-written contributions *to DXMT*. That does not restrict reading it, but credit it carefully |
| MoltenVK — github.com/KhronosGroup/MoltenVK | `5189f8de86ec` (2026-10-13) | Apache-2.0 | **Yes** (Apache-2.0 is GPL-3.0-compatible) |
| KosmicKrisp (Mesa Vulkan-on-Metal-4) — docs.mesa3d.org/drivers/kosmickrisp.html | not cloned | MIT (Mesa) **[inferred from Mesa's licensing; not checked per file]** | Yes |
| XenonRecomp — github.com/hedge-dev/XenonRecomp | README only | README states no licence (https://cdn.jsdelivr.net/gh/hedge-dev/XenonRecomp@main/README.md) | Ideas only until checked |
| Apple Metal Shader Converter, D3DMetal/GPTK | — | Proprietary | Ideas only, and never vendored (our AGENTS.md rule) |

---

## Problem 1. Descriptors written behind our back (tens of thousands of descriptor records a frame)

### What others do

**A. Make the host's descriptor bytes the stored state, so that a copy or a write is a memcpy (vkd3d-proton, DXMT).**
- vkd3d-proton compiles a separate device vtable for each GPU's descriptor size. Its `CopyDescriptorsSimple` then turns into a tightly specialised raw copy of driver descriptor bytes: `d3d12_device_CopyDescriptorsSimple_embedded_64_16_packed` ("RDNA2"), `_32_16_planar` ("RDNA3+"), `_32_32_planar` ("NV"), `_128_32_planar` ("Intel"). See `vkd3d-proton@71cae09:libs/vkd3d/device.c` lines ~6022–6421 and the variant table at ~8889–8898. The "embedded" mode encodes the heap pointer and index straight into the CPU handle (`libs/vkd3d/vkd3d_private.h`, `d3d12_desc_decode_embedded_resource_va`, ~1742–1816). Vulkan's new `VK_EXT_descriptor_heap` is now preferred over descriptor buffers when present (`device.c:145`, `state.c:8125`; DXVK too: `dxvk@1011dd9:dxvk.conf` "enableDescriptorHeap", ~441–460). Phoronix reports that heap support in vkd3d-proton landed in May 2026 behind `VKD3D_CONFIG=descriptor_heap` (https://phoronix.com/news/vkd3d-proton-descriptor-heaps). A Wine mailing-list post says the descriptor-buffer path regressed performance on RADV (https://list.winehq.org/archives/list/wine-gitlab@list.winehq.org/message/O2GG2G6VY4MAZ4JLWYS2NCRUTSW6KNW2) **[secondary]**.
- **DXMT's D3D12 backend on Metal**, the closest match to our stack. Its shader-visible heap *is* a Metal argument buffer of fixed 32-byte entries (`static_assert(sizeof(ShaderVisibleDescriptorGPUStorage) == 32)`):
  - a texture entry is `{ MTLResourceID (texture_view.gpuResourceID), metadata (array length << 32 | min LOD) }`;
  - a buffer entry is `{ gpuAddress + offset, metadata, counter gpuAddress }`.
  - `CopyDescriptors` is a struct copy of the CPU shadow plus the mapped argument-buffer entry.
  - See `dxmt@faa73e4:src/d3d12/d3d12_descriptor_heap.cpp` lines 28–75 and 345–356, and `d3d12_descriptor_heap.hpp` (the handle packs heap pointer and index).

**B. Never mirror the heap: read only the descriptors a draw uses, at draw time (shadPS4).** This fits our problem better, because the guest writes raw GFX descriptors (T#/V#/S#) to memory.
- The shader recompiler records, for each shader, where each "sharp" comes from: user-data registers, or a chain of pointers it calls the SRT.
- For pointer chains it **JIT-emits a small native "SRT walker" function** (with Xbyak). The walker copies just the referenced descriptors into a flat buffer for the draw. See `shadPS4@e94b979:src/shader_recompiler/ir/passes/flatten_extended_userdata_pass.cpp` (`RegisterWalkerCode`, `g_srt_codegen`).
- At bind time, `Rasterizer::BindBuffers`/`BindTextures` decode each sharp (`desc.GetSharp(info)`). They look up a cached image or view keyed by the decoded view info (`ImageViewInfo operator==` in `src/video_core/texture_cache/image_view.h`) and push the descriptors. See `src/video_core/renderer_vulkan/vk_rasterizer.cpp` ~785–1047.
- Buffer V#s need no host descriptor at all: they become device addresses (see problem 5).

**C. Xenia: one big bindless heap.**
- Its D3D12 backend notes that bindful binding is "many times" slower, "mainly because of CopyDescriptorsSimple, which takes the majority of UpdateBindings time" (`xenia@95a5c3e:src/xenia/gpu/d3d12/d3d12_command_processor.h` ~416–420).
- Bindless is the default: `d3d12_bindless` = true (`d3d12_command_processor.cc:32`).
- It keeps a free list and a "one-use descriptors" deque, recycled by submission (`view_bindless_heap_free_`, `view_bindless_one_use_descriptors_`, same header ~443–470).

### Metal-specific means

- **`MTLTextureViewPool`** (Metal 4, macOS 26+) gives a *contiguous range* of `MTLResourceID`s. The ID of slot *i* is the first ID plus *i*. `setTextureView(texture:descriptor:index:)` and `setTextureView(buffer:descriptor:offset:bytesPerRow:index:)` re-point a slot cheaply, and IDs can be reused (https://developer.apple.com/tutorials/data/documentation/metal/understanding-the-metal-4-core-api.md, "Texture view pools"; https://developer.apple.com/tutorials/data/documentation/metal/mtltextureviewpool.md).
  - **[inferred]** This is the nearest Metal equivalent to a D3D12 descriptor heap. Pool index = guest heap slot (or a cache slot). A guest descriptor change then costs one `setTextureView` plus one 8-byte store of the resource ID into the argument buffer, with no new `MTLTexture` object.
- Argument-buffer entries for buffers are raw `gpuAddress` values, and entries for textures are raw `gpuResourceID` values. DXMT already writes them as plain stores (above). The Metal Shader Converter descriptor-table entry format is also "64-bit GPU addresses or Metal resource IDs" at computed offsets (https://developer.apple.com/metal/shader-converter/; WWDC23 10125).
- Apple's MiniEngine port in WWDC26 session 357 queries offsets with `IRRootSignatureGetResourceLocations(...).topLevelOffset` rather than computing them; computing them gave "No error, just incorrect rendering" (https://developer.apple.com/videos/play/wwdc2026/357/, ~11:25).

### Recommendation [inferred]

Combine B and A:
1. Find which guest descriptors each pipeline actually reads, statically, as shadPS4 does.
2. Hash only those raw 32-byte records at draw time.
3. Map hash → pool slot in an `MTLTextureViewPool`-backed cache, so that an unchanged descriptor costs one hash lookup and a changed one costs a `setTextureView`.

Rebuilding a mirror of every record that changed in the heap pays for descriptors no draw reads. vkd3d-proton's lesson is to make the write path a memcpy of final host bytes and keep metadata out of the hot path.

**Abandoned or weaker approaches:**
- Bindful copying, in Xenia (quoted above).
- `VK_EXT_descriptor_buffer` as the long-term model, in vkd3d-proton and DXVK. Both now prefer `VK_EXT_descriptor_heap` (dxvk.conf ~441–460; the Phoronix article above).

---

## Problem 2. Textures in guest memory (detiled host copies; noticing guest writes)

### What others do

**Page-protection write watching, plus hashing only where a page is shared.** All three major projects do this.
- **shadPS4.** `PageManager` keeps per-4 KiB-page reference counts of read and write watchers. It coalesces neighbouring pages into one `Protect()` call (`shadPS4@e94b979:src/video_core/page_manager.cpp` ~40–210; `PM_PAGE_BITS = 12` in `page_manager.h:28`).
  - On Linux it prefers `userfaultfd` and falls back to signals (`page_manager.cpp` ~290–453). On macOS only signals are available.
  - Texture flags are `CpuDirty`, `GpuDirty` and `MaybeCpuDirty` (`texture_cache/image.h:29–35`). A fault marks the images on that page dirty and untracks them (`texture_cache.cpp` `InvalidateMemory`, ~188–220).
  - Images *smaller than a page* that share it get `MaybeCpuDirty`. They are confirmed with an XXH3 hash before re-upload (`texture_cache.cpp` ~179–185 and ~866–880).
  - Buffers use a two-level bitmap: 64 pages per u64 word, 16 MiB regions (`buffer_cache/region_definitions.h`).
  - Detiling runs on the GPU (`video_core/host_shaders/tiling.comp`).
- **RPCS3.** Each texture section picks `section_protection_strategy::lock` (mprotect) or `::hash`. Ranges shorter than `min_lockable_data_size` are hashed (`rpcs3@0ca5eb0:rpcs3/Emu/RSX/Common/texture_cache.cpp` ~25–44; `texture_cache_utils.h` ~20–40).
  - mprotect calls are **queued and merged**, then flushed in batches (`rpcs3/Emu/RSX/Host/MM.cpp`, `g_deferred_mprotect_queue`, `mm_defer_mprotect_internal`).
  - There is also a "texture cache predictor" (`Common/texture_cache_predictor.h`). Licence: GPL-2.0-only, so ideas only.
- **Xenia.** "Shared memory" is one GPU buffer mirroring all 512 MiB of guest physical memory. Pages are uploaded on demand and write-protected afterwards. A single write fault fires every one-shot invalidation callback on that page (`xenia@95a5c3e:src/xenia/memory.h` ~373–450; `gpu/shared_memory.h` ~24–148).
  - Explicit cost note: "exceptions are expensive, it's better to unprotect multiple pages as a result of a write access violation", so the handler unprotects the largest safe surrounding range (`memory.h` ~409–413).
  - Textures are untiled from that buffer by compute "texture load shaders" (`gpu/texture_cache.h` ~278–399; `gpu/shaders/texture_load_*.cs.xesl`). Each texture keeps `base_outdated_`/`mips_outdated_` plus watch handles (`texture_cache.h` ~222–275).
- **Yuzu line.** CPU writes go through the JIT's page table, so "rasterizer-cached" pages are routed to a slow path that marks them dirty, with no OS fault. CPU writes are also *cached* until a flush (https://git.openpunk.com/OpenPunk/yuzu/src/commit/79afdeaf0832a77d259ee5fc87fcec336f554381/src/video_core/buffer_cache; https://yuzu-mirror.github.io/entry/yuzu-bcr) **[secondary]**. **[inferred]** We cannot copy this, because Rosetta, not us, translates the guest's stores.

### macOS obstacles

- Under Rosetta, translated code sees **4 KiB pages** while the host uses 16 KiB (https://wwdcnotes.com/documentation/wwdc20-10214-port-your-mac-app-to-apple-silicon/). shadPS4 runs as x86-64 under Rosetta on macOS (`documents/building-macos.md`: `-DCMAKE_OSX_ARCHITECTURES=x86_64`). It protects at 4 KiB granularity (`PM_PAGE_BITS = 12`) and still walks some mappings in 16 KiB steps (`src/core/address_space.cpp` ~849, ~878).
  - **[unverified]** How Rosetta implements a 4 KiB `mprotect` inside a 16 KiB host page. Assume it costs at least as much as a native fault, and measure it.
- shadPS4 records that on arm64 Macs the address range 0x10_0000_0000–0x6F_FFFF_FFFF is a "GPU carveout", and that the commpage sits at 0xFC0000000. It splits its guest reservation around both (`src/core/address_space.cpp` ~26–47, ~687–700). Check our guest layout against both.
- **[inferred]** No `userfaultfd` equivalent exists on macOS. Faults come as SIGSEGV/SIGBUS, which Rosetta delivers after its own Mach exception handling. RPCS3's batched mprotect and Xenia's "unprotect the widest range" heuristics are the means of reducing the number of faults.

### Recommendation [inferred]

Use the shadPS4/RPCS3 hybrid:
- write-protect large textures, page-granular, with merged protect calls;
- hash only sub-page textures that share pages;
- on a fault, unprotect the widest safe range (Xenia);
- detile in compute from a GPU-visible mirror of guest memory (Xenia, shadPS4).

On unified memory the "mirror" can be a no-copy `MTLBuffer` over guest pages (`newBufferWithBytesNoCopy`, page-aligned) **[inferred; check the 16 KiB alignment rules]**. That removes the upload step, leaving only the dirty tracking.

---

## Problem 3. Thousands of small draws and dispatches, encoded on one thread under a lock

### What others do

- **DXMT (Metal):**
  - The application thread records compact commands into chunks. A dedicated **"dxmt-encode-thread"** at time-critical priority turns chunks into Metal (`dxmt@faa73e4:src/dxmt/dxmt_command_queue.cpp` ~37–57, ~168–185), and a "finish thread" waits for completion.
  - Commands are recorded as a linked list of small `wmtcmd_*` structs. One Wine unix call replays them all (`src/winemetal/unix/winemetal_unix.c` ~844–905), so the cost of a call into Metal is paid once per batch.
  - Before encoding, an **encoder optimiser merges adjacent render passes with matching attachments, and folds clears and resolves into them** (`src/dxmt/dxmt_context.cpp` ~861, ~1310–1440; it counts `render_pass_optimized`, `clear_pass_optimized` and `resolve_pass_optimized`).
  - Its resources use `HazardTrackingModeUntracked` and its own fences (`dxmt_command_queue.cpp` ~43–51).
- **DXVK:** a "CS thread" (`dxvk@1011dd9:src/dxvk/dxvk_cs.h/.cpp`) and a separate **descriptor copy worker** (`src/dxvk/dxvk_descriptor_worker.h`).
- **Xenia:** a deferred command list (`DeferredCommandList` in `d3d12_command_processor.h:414`) on its own command-processor thread.
- **RPCS3:** "Multithreaded RSX" offloads DMA and transfers (`rpcs3/Emu/RSX/RSXOffload.cpp`; option `multithreaded_rsx`, default off, in `Emu/system_config.h:161`).
- **MoltenVK** findings and switches (`MoltenVK@5189f8d:Docs/`):
  - `MVK_CONFIG_PREFILL_METAL_COMMAND_BUFFERS=0` (one Metal command buffer per submit, "the fastest option");
  - `MVK_CONFIG_USE_METAL_ARGUMENT_BUFFERS=1` ("in most cases improves performance");
  - `MVK_CONFIG_USE_MTLHEAP`;
  - `MVK_CONFIG_SYNCHRONOUS_QUEUE_SUBMITS` (`MoltenVK_Configuration_Parameters.md` ~301–618).
  - `Whats_New.md` records adopting residency sets ("Use Metal residency sets when available") and replacing barriers with Metal fences (~281). In 1.4.1 it added a "New descriptor state tracker implementation to improve performance", and untracked buffers "to avoid encoder serialization" (~119–121). The per-resource `useResource` path still exists (`MoltenVK/MoltenVK/Commands/MVKCommandEncoderState.mm` ~52–57).
- **Metal 4 itself** (https://developer.apple.com/tutorials/data/documentation/metal/understanding-the-metal-4-core-api.md):
  - command buffers are created from the device and committed as a group (`commit:count:`), so each worker thread can encode its own;
  - `MTL4ComputeCommandEncoder` merges blit, compute and acceleration-structure encoding (fewer encoder switches);
  - render passes can be **suspended and resumed across command buffers**, which replaces the parallel encoder;
  - argument tables are reusable across encoders;
  - all resources are untracked, and synchronisation is explicit with stage barriers (`barrierAfterStages`, WWDC26 357 ~12:34);
  - residency sets are the only residency mechanism.

### Recommendation [inferred]

- Split guest command-stream parsing (guest thread) from Metal encoding (N worker threads, each with its own `MTL4CommandBuffer` and allocator), and commit the frame with `commit:count:`.
- Keep DXMT's two ideas: a compact command list recorded first, and an optimiser pass that merges passes and drops redundant state before encoding.
- Put all guest-memory buffers and the texture pool in one or a few residency sets attached to the queue, so no `useResource` is called per draw.
- Use one compute encoder per run of dispatches, with barriers instead of encoder breaks.

---

## Problem 4. Guest waves of 64 lanes on 32-lane host SIMD groups

### What others do

- **shadPS4 is the only project in the wild I found that lowers wave64 to smaller host subgroups**, and only for compute shaders. See `shadPS4@e94b979:src/shader_recompiler/ir/passes/lower_wave64_pass.cpp`, which is added in 2026 and runs only when `profile.subgroup_size != 64` and the workgroup has more than 32 threads:
  - `Ballot` → each 32-lane subgroup writes its 32-bit mask to an LDS scratch slot, then barrier, then reads back a u64, then barrier;
  - `ReadLane` with an immediate lane → read from the half that owns the lane, through LDS;
  - `MaskedBitCount` (mbcnt) → computed from `LocalInvocationIndex & 63`;
  - `WaveId` → subgroup ID shifted right by log2(64/32).
  - **Limits:** only in *uniform* control flow. It logs "instruction in non uniform control flow" and skips otherwise.
  - Where Vulkan permits it, the device asks for `requiredSubgroupSize = 64` (`vk_compute_pipeline.cpp:24–28`, `vk_graphics_pipeline.cpp:249–253`). There is no lowering for graphics stages.
- shadPS4 also inserts LDS barriers, because GCN waves rely on lockstep execution and host compilers reorder LDS accesses (`ir/passes/shared_memory_barrier_pass.cpp` ~125–150).
- **vkd3d-proton does not emulate wave sizes.** It maps `[WaveSize(min,max,pref)]` onto `requiredSubgroupSize` where the device can, and fakes it "in a dummy kind of way" when min equals max (`libs/vkd3d/state.c` ~3135–3285). For broken titles it relies on per-game quirks such as `FORCE_MAX_WAVE32`, `FORCE_MIN_WAVE32`, `CLAMP_WAVE_SIZE_TO_THREAD_GROUP32` ("Some games assume they can get away with only <= wave32") (`include/vkd3d_shader.h` ~494–589).
- The HLSL spec allows `[WaveSize]` values from 4 to 128 and a range form in SM 6.8 (https://microsoft.github.io/DirectX-Specs/d3d/HLSL_SM_6_6_WaveSize.html; https://microsoft.github.io/hlsl-specs/proposals/0013-wave-size-range/). A runtime refuses shaders whose `WaveSize` the device lacks, and NVIDIA is fixed at 32 (https://nelcit.github.io/shader-clippy/rules/wavesize-attribute-missing) **[secondary, unverified]**. I found no driver note on emulating wave64 on 32-wide hardware.
- The Metal Shader Converter page states support for SM 6.0 wave intrinsics but says nothing on lane count (https://developer.apple.com/metal/shader-converter/).

### Recommendation [inferred]

Follow shadPS4's design: an IR pass that rewrites cross-lane operations in uniform control flow into a pair of 32-lane operations combined through threadgroup memory.
- Extend it with predicated EXEC masks for divergent flow: keep a 64-bit EXEC as two 32-bit halves in registers, and do lane-crossing operations through threadgroup memory.
- Classify shaders first. Most have no cross-lane operations and need nothing.
- Its GPL-2.0-or-later licence allows direct reuse.

---

## Problem 5. Shaders that read guest memory through page tables

### What others do

**shadPS4's BDA page table with a GPU fault buffer** (`shadPS4@e94b979`):
- Every DMA or pointer access in the shader calls `get_bda_pointer`. It looks up a per-page table of host device addresses (`BdaPagetable`).
- If the entry is 0, the shader **sets a bit in a fault bitmap** (`FaultBuffer`) and returns null (`src/shader_recompiler/backend/spirv/spirv_emit_context.cpp` ~1219–1275).
- After the submission, `FaultManager::ProcessFaultBuffer` runs a small compute pass that compacts the faulted pages (`video_core/host_shaders/fault_buffer_process.comp`). It reads them back (up to 1024 page faults per area, 8 pending areas) and makes those pages resident for the next use (`video_core/buffer_cache/fault_manager.cpp/.h`).
- Before a draw whose shader `uses_dma`, `buffer_cache.SynchronizeDmaBuffers()` brings resident ranges up to date (`vk_rasterizer.cpp` ~443–462; `buffer_cache.cpp` ~320–328).
- Guest memory is backed by sparse "arenas" (`buffer_cache.cpp` ~330–360).
- **Trade-off:** the first access in a frame returns null (wrong data once), and later frames are correct.

**Xenia** sidesteps the problem: all of guest physical memory is one GPU buffer, so memexport and fetches index it directly (`gpu/shared_memory.h`; `dxbc_shader_translator_memexport.cc`).

### Recommendation [inferred]

Unified memory makes Xenia's version cheap for us:
- Expose guest memory as one or a few large no-copy `MTLBuffer`s. On M5 Ultra, 256 GB covers the whole guest.
- Translate a guest VA with a GPU-resident page table: guest page → `gpuAddress` of the backing buffer plus offset, in the shadPS4 style.
- Keep the fault bitmap for pages not yet mapped or tracked.

Because the data already sits in host memory, a miss only has to *register* the page (tracking and residency), not copy it. We can then fault a page in on demand, which shadPS4 cannot (no GPU fault recovery exists on any API).

---

## Problem 6. First-use shader and pipeline compile stalls

### What others do

- **RPCS3: an interpreter ubershader while compiling asynchronously.** `shader_mode::async_with_interpreter` is the default (`rpcs3@0ca5eb0:rpcs3/Emu/system_config.h:131`; enum in `system_config_types.h` ~304–310). The interpreter is `rpcs3/Emu/RSX/VK/VKShaderInterpreter.{h,cpp}` and `Emu/RSX/Program/ShaderInterpreter.*`, with async scheduling in `VK/VKAsyncScheduler.*` and `VKPipelineCompiler.*`. Licence: GPL-2.0-only, ideas only.
  - **[inferred]** An interpreter for GFX10 ISA in MSL is far bigger than RPCS3's RSX interpreter. It is likely viable only for a reduced subset, or as a "skip draw / reuse last" fallback.
- **DXVK: Graphics Pipeline Library** compiles at shader-creation time and builds optimised pipelines in the background (`dxvk@1011dd9:README.md` "Graphics Pipeline Library"; `dxvk.conf` `numCompilerThreads`, `enableGraphicsPipelineLibrary` ~395–436).
  - **Abandoned:** DXVK's old state cache. **[recollection-based, not checked in this tree]** It was removed when GPL arrived; the current README only describes GPL.
- **Xenia** can dump translated shaders (`--dump_shaders`, https://www.mintlify.com/emoose/xenia/gpu/trace-viewer) **[secondary]**.
- **DXMT** keeps a persistent internal shader cache (`DXMT_SHADER_CACHE`, `DXMT_SHADER_CACHE_PATH`, `docs/DEVELOPMENT.md`; `src/dxmt/dxmt_shader_cache.cpp`).
- **MoltenVK:** `MVK_CONFIG_SHOULD_MAXIMIZE_CONCURRENT_COMPILATION` (macOS 13.3+) (`MoltenVK_Configuration_Parameters.md` ~422–429).
- **Metal 4:**
  - `MTL4Compiler` is multithreaded by default.
  - **Unspecialised ("flexible") render pipelines** are compiled once and specialised cheaply for colour formats and blend state with `newRenderPipelineStateBySpecializationWithDescriptor:pipeline:error:`.
  - `MTL4Archive` stores IR and GPU binaries, and `MTL4PipelineDataSetSerializer` collects them while pipelines are created (https://developer.apple.com/documentation/metal/using-the-metal-4-compilation-api.md; https://developer.apple.com/documentation/metal/mtl4archive.md; https://developer.apple.com/documentation/metal/mtl4compiler/newrenderpipelinestatebyspecializationwithdescriptor:pipeline:error:.md).
  - A forum report says many threads serialising into one `MTL4PipelineDataSetSerializer` crashed (https://developer.apple.com/forums/thread/856142) **[unverified user report]**.

### Recommendation [inferred]

1. Translate ahead of time: we can already sweep the whole shader corpus offline. Keep a per-user `MTL4Archive` built from a harvest run.
2. At run time, compile asynchronously on many cores (36 are available) with Metal 4 flexible pipelines, so render-target and blend permutations do not recompile.
3. When a pipeline is not ready, skip the draw (async-recompiler style) rather than stall. An interpreter is a later option.

---

## Problem 7. Everything runs translated (Rosetta), including the host renderer

### What others did

- **RPCS3 measured Rosetta against a native arm64 build:** a Ratchet & Clank title ran at about 26 fps under Rosetta 2 and about 64 fps native (RPCS3 arm64 announcement, https://rpcs3.net/blog/?p=2011, as reported by https://www.tomshardware.com/video-games/playstation/sony-playstation-3-emulator-rpcs3-now-natively-supports-arm64-architecture-including-raspberry-pi-5) **[secondary; the blog returned 403 to my fetch]**. RPCS3 has its own JIT, so its gain includes CPU translation; ours is only the host side **[inferred]**.
- **shadPS4 on macOS runs the whole emulator x86-64 under Rosetta**, the same position as us (build guide; README needs macOS 26+). It reports no performance numbers. One third-party page says very few games are playable on macOS (https://mac.softpedia.com/get/Games/shadPS4.shtml) **[secondary]**.
- **DXMT** offers an **ARM64EC** cross build (`dxmt@faa73e4:build-arm64ec.txt`, `-marm64x`). That is Windows-on-ARM's hybrid ABI for mixing native and emulated code in one process. On macOS its Metal side is a unixlib reached through a thunk layer (`src/winemetal/*_thunks.c`). Its build guide says x86_64 LLVM for cross builds "at the moment", otherwise arm64, "since Intel Macs and Rosetta 2 are being deprecated" (`docs/DEVELOPMENT.md`).
  - **[inferred]** macOS has no mixed-architecture process, so the native-host route for us is **a second, native arm64 process**: a GPU server that owns Metal, shares guest memory through a shared mapping (`shm_open`/`mmap` of the same file, as shadPS4 does for its backing memory, `address_space.cpp` ~735–770), and takes a command ring. The Rosetta side would only parse the guest command stream and write compact command records (DXMT's `wmtcmd` idea).
- **D3DMetal/GPTK**: no public internals. Apple's pages say only that it evaluates unmodified Windows games through Rosetta 2 and D3DMetal, and that version 4 adds Metal 4 (https://developer.apple.com/games/game-porting-toolkit). WWDC26 session 357 covers the Metal Shader Converter root-signature runtime, residency sets and stage barriers, not D3DMetal internals (https://developer.apple.com/videos/play/wwdc2026/357/).

### Static recompilation (to remove Rosetta from the guest side)

- **XenonRecomp** (PPC → C++):
  - indirect calls go through a runtime "perfect hash" table placed after the image (the original 8 GB table caused memory pressure);
  - jump tables are found by pattern (`mtctr r0`/`bctr`) and written to TOML, and "No fully generic solution exists";
  - **SEH exceptions are not supported**;
  - setjmp/longjmp are redirected to native code; mid-asm hooks are declared in TOML;
  - local-variable optimisations cut "several milliseconds" of frame time (https://cdn.jsdelivr.net/gh/hedge-dev/XenonRecomp@main/README.md).
- **N64Recomp:** a literal per-instruction translation into C functions, with metadata giving function boundaries (https://github.com/N64Recomp/N64Recomp) **[secondary summary]**.
- **x86-64 → AArch64 static translation:**
  - "Elevator" (arXiv 2605.08419, 2026) claims performance on par with or better than QEMU user-mode JIT on SPECint 2006. It gives no comparison with Rosetta (https://arxiv.org/abs/2605.08419).
  - "No Bit Left Behind" (arXiv 2609.16423) finds brute-force lifting's code growth and slowdown impractical (https://arxiv.org/pdf/2609.16423).
  - **[inferred]** Neither shows a gain over Rosetta, which already does ahead-of-time translation with hardware TSO. Static recompilation of a modern x86-64 title with SEH, a JIT-free but indirect-heavy codebase, is a research project, not a lever for 500 → 33 ms.

### Recommendation [inferred]

Move the host renderer, not the guest, out of Rosetta: a native arm64 GPU process behind a shared-memory ring.
- First measure how much frame time is renderer CPU work; problems 1–3 suggest most of it is.
- Then re-check that the DXMT-style compact command list plus the encoding threads of problem 3 is the right interface to the ring.

---

## Xbox One / Series efforts

- **WinDurango** and **XWine1** are compatibility layers, not emulators: they run Xbox One executables on Windows or Wine by reimplementing system DLLs. One gaming-press piece puts it as "not actually using emulation at all" (https://gamesradar.com/platforms/xbox-one/after-11-years-xbox-one-emulators-are-finally-coming-to-pc-but-theyre-not-actually-using-emulation-at-all). A wiki reports that as of February 2025, Minecraft: Xbox One Edition is fully supported and some other titles reach the title screen (https://emulation.gametechwiki.com/index.php/Xbox_One). It describes D3D11.X as D3D11 with D3D12 parts **[secondary]**.
- I found no public D3D12.X work in either project. A 2026 overview calls both experimental research projects (https://www.itechguides.com/xbox-one-emulators-for-windows-pc-in-2026-what-actually-exists/) **[secondary]**.

## PS5 efforts (closest to RDNA2 shaders)

- SharpEmu and Kyty/KytyPS5 boot some titles. A few run at 60 fps, and none runs a full large PS5 game (https://www.notebookcheck.net/PS5-emulation-hits-new-milestone-SharpEmu-now-runs-six-games-at-60-FPS.1409228.0.html; https://www.tomshardware.com/video-games/playstation/ps5-emulation-ramps-up-in-wake-of-sonys-end-to-physical-media-ps5-titles-now-booting-across-different-emulators-with-rapid-community-development-for-both-2d-and-3d-games) **[secondary]**.
- I found no design documents on their RDNA2 shader handling. shadPS4 (GCN, also wave64) remains the best code reference.

## Other notes

- **KosmicKrisp** (LunarG, Mesa) is a Vulkan 1.4 conformant driver on Metal 4. It was bindless from the start, and its next priorities include descriptor heap support (https://docs.mesa3d.org/drivers/kosmickrisp.html; https://www.phoronix.com/news/KosmicKrisp-Vulkan-1.4-2026). Phoronix reports its performance has tripled since Vulkan 1.3 conformance and is "not too far behind native Metal" **[secondary]**.
  - RPCS3 now offers it as an alternative to MoltenVK on macOS 26+ (https://www.notebookcheck.net/RPCS3-gets-much-needed-improvement-on-macOS-as-it-gets-major-graphics-update.1437220.0.html) **[secondary]**.
  - Its Mesa source, MIT-licensed **[inferred]**, is the best open reference for how to drive Metal 4 argument tables, residency sets and barriers. I did not read it in this pass.
- **Xenia trace recording:**
  - `--trace_gpu_prefix` and `--trace_gpu_stream`, with F4 for a single frame (`xenia@95a5c3e:src/xenia/gpu/gpu_flags.cc:12–14`, `graphics_system.cc:120, 306–310`);
  - writer, reader and player in `gpu/trace_writer.cc`, `trace_reader.cc` and `trace_player.cc`, with a viewer in `trace_viewer.cc`.
  - **[inferred]** This is worth copying as an offline, game-free benchmark harness for problems 1–3. The trace files are game data and stay outside the repo.
