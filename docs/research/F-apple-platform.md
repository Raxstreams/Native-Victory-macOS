# F. Apple platform facts for the 33 ms plan (Metal 4, Apple GPU, MSC 4.x, MetalFX, Rosetta, VM)

Researched 2026-11-27. Primary sources are Apple documentation (fetched as `.md` from developer.apple.com), WWDC/Tech Talk transcripts, the Metal Feature Set Tables PDF (dated October 23, 2026), and the Metal Shader Converter 4.0.3 manual and headers installed with the converter (`/opt/metal-shaderconverter/docs/UserManual.md`, `/usr/local/include/metal_irconverter*/`; the same manual is published at https://developer.apple.com/metal/shader-converter/).

Labels: **[Apple]** Apple documentation or session; **[3rd]** forum, blog, press or paper; **[Measured]** a microbenchmark I ran on the target M5 Ultra, macOS 27.0 (26A428), as both an x86_64 (Rosetta) and an arm64 binary, trivial 32-thread kernels, one or two runs each, so read the numbers as orders of magnitude; **[Inference]** my reasoning, not stated by a source.

---

## 0. Measured on the target machine (read this first)

All from small C/Objective-C probes. The Metal probes used only Apple's public API.

| Probe | x86_64 under Rosetta | arm64 native |
|---|---|---|
| `sysctl.proc_translated` | 1 | 0 |
| `getpagesize()` / `vm_page_size` | **4096 / 4096** | 16384 / 16384 |
| `vm_kernel_page_size` | **16384** | 16384 |
| `mprotect` of a single 4 KiB page at a 4 KiB offset | succeeds, and protection really is 4 KiB granular (a write to +8 KiB in the same 16 KiB page did not fault, a write to +0 did) | fails (EINVAL) |
| Write fault on a read-only page, handled by a SIGBUS/SIGSEGV handler that calls `mprotect` RW (80,000 / 20,000 faults) | **~20.5 µs per fault** (per 4 KiB page) | ~5.2 µs per fault (per 16 KiB page) |
| `mprotect` RO over 128 MiB | 1.36 ms | 0.34 ms |
| `mach_vm_region(VM_REGION_EXTENDED_INFO)` on 128 MiB | 0.25 ms; counts in 4 KiB units | 0.23 ms |
| `mach_vm_page_range_query` on 128 MiB | 17.4 ms (0.22 µs per 4 KiB page) | 4.4 ms (0.22 µs per 16 KiB page) |
| Dirty bit after `MADV_FREE_REUSABLE` + `MADV_FREE_REUSE` | still dirty (no user-space way found to clear it) | same |
| `mach_vm_allocate` with `VM_FLAGS_SUPERPAGE_SIZE_ANY` / `_2MB` | KERN_INVALID_ARGUMENT | KERN_INVALID_ARGUMENT |
| CPUID AVX/AVX2/FMA/F16C/BMI1/BMI2/LZCNT, `hw.optional.avx2_0` | **all 0 by default**; **all 1 with `ROSETTA_ADVERTISE_AVX=1`**; AVX-512F 0 | n/a |
| `supportsFamily` Apple10 / Metal4 | yes / yes | yes / yes |
| `MTL4CommandQueue`, `MTL4CommandAllocator`, `MTL4Compiler`, `MTLIOCommandQueue` creation | all succeed | all succeed |
| `threadExecutionWidth` (trivial kernel) | 32 | 32 |
| `maxThreadgroupMemoryLength` | 32,768 | 32,768 |
| `maxBufferLength` / `recommendedMaxWorkingSetSize` | 167 GiB / 222 GiB | same |
| `supportsCounterSampling` | atStageBoundary only | atStageBoundary only |
| `supportsBCTextureCompression` / `depth24Stencil8PixelFormatSupported` | yes / **no** | yes / no |
| `maximumConcurrentCompilationTaskCount` | 36 | 36 |
| `newBufferWithBytesNoCopy` with a 4 KiB-aligned (not 16 KiB-aligned) pointer or length | accepted | accepted |

GPU-side cost of many tiny commands (2,000 trivial dispatches, warm second run):

| Encoding pattern | Rosetta: commit to done | Native: commit to done |
|---|---|---|
| Classic `MTLComputeCommandEncoder`, serial dispatch type, 1 encoder × 2,000 | 4.9 ms (≈2.4 µs per dispatch) | 3.7–6.6 ms |
| Classic, **concurrent dispatch type**, unretained command buffer, 1 encoder × 2,000 | **0.83 ms** (≈0.4 µs per dispatch) | 0.7–1.0 ms |
| Classic, 2,000 encoders × 1 dispatch | 4.5 ms (first cold run 11 ms, 4 ms of "kernel time") | 4.7 ms (first run 6.7 ms) |
| `MTL4ComputeCommandEncoder`, 1 encoder, no barriers | **1.2 ms** | 0.9 ms |
| MTL4, `barrierAfterEncoderStages:Dispatch beforeEncoderStages:Dispatch` before every dispatch | 5.7–6.1 ms (≈2.4 µs per barrier) | 2.7–3.0 ms |
| MTL4, a barrier every 16 dispatches | **0.47 ms** | 0.8 ms |
| MTL4, 2,000 encoders × 1 dispatch | **9–15 ms** (≈5–7 µs per encoder) | 9–14 ms |
| CPU encode cost per dispatch (inside one encoder) | 0.08–0.13 µs | 0.09–0.16 µs |
| CPU cost per new encoder | 1.7–1.8 µs (MTL4), 0.3–1.8 µs (classic) | 1.0 µs (MTL4), 0.2–0.3 µs (classic) |

What these say **[Inference]**:
- On this GPU the dominant per-command cost is not CPU encoding (about 0.1 µs a dispatch, roughly the same under Rosetta) but the **GPU-side serialisation**: each implicit (classic serial encoder) or explicit (MTL4 barrier) dispatch-to-dispatch dependency costs about 2 µs of GPU time, and each encoder boundary costs about 5 µs. 8,200 serialised dispatches ≈ 20 ms; 4,300 draws plus a few thousand encoder boundaries could be another 10–30 ms. Cutting dependencies (concurrent dispatch, batched barriers) and encoder counts matters more than threading the encoder.
- Classic "kernel time" was 4 ms on the first, cold command buffer and 0.03 ms after. Large kernel time is first-use or residency work, not a per-command tax (see §2.4).
- Rosetta does not slow Metal encoding measurably in these probes, but it makes page faults about 4× dearer per fault and 16× dearer per byte (4 KiB pages).

---

## 1. Metal 4

### 1.1 What it is and where it runs
- Metal 4 is part of the Metal framework. It runs on Apple M1 and later and A14 and later, and uses "the same Metal device that your app uses today" **[Apple]** https://developer.apple.com/videos/play/wwdc2025/205/
- The feature tables list the Metal 4 programming model from Apple7. M5-series is **Apple10**. The table already lists an M6-series as Apple11 **[Apple]** Metal Feature Set Tables PDF https://developer.apple.com/metal/capabilities/ (PDF dated October 23, 2026).
- The MTL4 types are new protocols, not subclasses: `MTL4CommandQueue`, `MTL4CommandBuffer`, `MTL4RenderCommandEncoder`, and `MTL4ComputeCommandEncoder`, which replaces the compute, blit and acceleration-structure encoders. The API reference availability is macOS 26.0+, for example `MTL4CounterHeap` **[Apple]** https://developer.apple.com/documentation/metal/understanding-the-metal-4-core-api.md , https://developer.apple.com/documentation/metal/mtl4counterheap.md
- **Mixing:** "You can incrementally adopt Metal 4 over time… Portions of your app can individually switch to submitting work to an MTL4CommandQueue." `MTLEvent` and `MTLSharedEvent` "work with any combination of MTLCommandQueue and MTL4CommandQueue instances" **[Apple]** https://developer.apple.com/documentation/metal/understanding-the-metal-4-core-api.md . Placement sparse mapping needs an MTL4 queue even if rendering stays on a classic queue, synchronised with an event **[Apple]** https://developer.apple.com/videos/play/wwdc2025/205/
- **Rosetta:** no Apple statement found either way. **[Measured]** In an x86_64 translated process, `supportsFamily(Metal4)` is true and `MTL4CommandQueue`, `MTL4CommandAllocator`, `MTL4Compiler`, argument tables, residency sets, barriers and `MTLIOCommandQueue` all work (§0).

### 1.2 What changes for thousands of small commands
| Feature | What Apple says | Source |
|---|---|---|
| Command buffers from the device, reusable indefinitely, encoded on any thread, committed in groups (`commit:count:`) | "Command buffers are independent of one another, making it easy for your app to encode them in parallel" | https://developer.apple.com/videos/play/wwdc2025/205/ ; https://developer.apple.com/documentation/metal/understanding-the-metal-4-core-api.md |
| `MTL4CommandAllocator` | memory grows as you encode; reset only once the GPU has finished; "Command allocators aren't thread safe, so use different allocators for different threads" | https://developer.apple.com/videos/play/wwdc2025/254/ |
| No implicit retains | each MTL4 command buffer "doesn't create strong references to resources" (like unretained command buffers) | https://developer.apple.com/documentation/metal/understanding-the-metal-4-core-api.md |
| Argument tables | encoders "don't have methods that bind individual buffers, textures, and heaps"; tables are created up front, shared across stages and encoders, sized to the bind points you need (one buffer for bindless); "At draw and dispatch time, Metal collects the arguments… it's safe to set a new resource to a bind index between draw calls" | https://developer.apple.com/documentation/metal/understanding-the-metal-4-core-api.md ; https://developer.apple.com/videos/play/wwdc2025/254/ |
| Argument table limits | equal to the classic per-stage limits: 31 buffers, 128 textures, 16 samplers | Feature Set Tables PDF, footnote 2 of the limits table |
| Unified compute encoder | dispatches, blits and AS builds in one encoder: "Without any additional synchronization, these commands run concurrently" | https://developer.apple.com/videos/play/wwdc2025/254/ |
| Fewer render encoders | color attachment mapping (one encoder serves pipelines with different output layouts); suspend/resume merges render passes across command buffers committed together | https://developer.apple.com/videos/play/wwdc2025/254/ |
| No hazard tracking | "In Metal 4, the framework considers all resources untracked" | https://developer.apple.com/documentation/metal/understanding-the-metal-4-core-api.md |
| Barriers | encoder (pass) barriers `barrierAfterEncoderStages:beforeEncoderStages:visibilityOptions:` and queue barriers `barrierAfterQueueStages:beforeStages:`, filtered by stage; "choose appropriate stages to avoid over-synchronizing" | https://developer.apple.com/videos/play/wwdc2025/254/ |
| Residency sets | the only residency mechanism; attach long-lived sets to the queue and changing ones to command buffers; "Prefer having fewer residency sets with more resources each"; "It can take time to prepare large resources" | https://developer.apple.com/videos/play/wwdc2025/254/ |
| Texture view pools | lightweight views with contiguous `MTLResourceID`s (128 M entries on Apple7/8, 256 M on Apple9+) | https://developer.apple.com/documentation/metal/understanding-the-metal-4-core-api.md ; Feature Set Tables PDF |
| Placement sparse buffers and textures | allocated with no pages; pages come from a placement heap; mapping is done on an MTL4 queue. Apple8+, and all Apple7 Macs | https://developer.apple.com/videos/play/wwdc2025/205/ ; Feature Set Tables PDF footnote 9 |
| Counter heaps | `MTL4CounterHeap` with `writeTimestamp(granularity: .relaxed/.precise …)` on MTL4 encoders, up to 32 heaps a process | https://developer.apple.com/documentation/metal/mtl4timestampgranularity.md ; Feature Set Tables PDF |

### 1.3 Compilation
- `MTL4Compiler` is separate from the device. It inherits the calling thread's QoS, and the OS prioritises compile requests from higher-priority threads **[Apple]** https://developer.apple.com/videos/play/wwdc2025/205/
- Size the compile thread pool from `maximumConcurrentCompilationTaskCount` (the session says "default 2" on OSes without it) **[Apple]** https://developer.apple.com/videos/play/wwdc2025/254/ . **[Measured]** It is 36 on this machine.
- Flexible render pipeline states: compile an unspecialised pipeline once, then specialise colour formats, write masks and blending quickly, at "a small GPU performance overhead" **[Apple]** https://developer.apple.com/videos/play/wwdc2025/254/
- Ahead of time: an `MTL4PipelineDataSetSerializer` captures descriptors to a `.mtl4-json` script, `metal-tt` builds a Metal archive, and at runtime you look up with `MTL4Archive newRenderPipelineStateWithDescriptor:` and fall back to the compiler on a miss. Misses come from "no matching pipeline, incompatible OS, or incompatible GPU architecture"; with AOT, load time "shrinks to almost zero" **[Apple]** https://developer.apple.com/videos/play/wwdc2025/254/

### 1.4 Costs and limits
- Up to 32 residency sets per queue and 32 per command buffer **[Apple]** Feature Set Tables PDF.
- Residency sets "don't support sparse heaps or sparse textures, and their methods aren't thread-safe". Adding a resource that lives in a heap makes the whole heap resident **[Apple]** https://developer.apple.com/documentation/metal/mtlresidencyset.md
- No automatic hazard tracking, so missed barriers are silent races. Barriers are stage-to-stage, so a texture-to-texture dependency cannot be expressed more finely than a stage **[Apple]** https://developer.apple.com/documentation/metal/understanding-the-metal-4-core-api.md
- **[Measured]** In MTL4 an encoder boundary costs about 5–7 µs of GPU time and a dispatch-to-dispatch barrier about 1.5–2.5 µs (§0). Metal 4 is not free of per-pass cost.
- Apple10 adds raster and depth/stencil state in indirect command buffers. "Indirect command buffer support for memory barriers (rendering)" is Apple9+ **[Apple]** Feature Set Tables PDF. Whether ICBs execute inside MTL4 encoders on this OS was not checked.
- Nothing about command encoding or residency was announced for macOS 27 (WWDC26). The WWDC26 Metal guide lists only quantized tensors, the MetalFX neural upscaler and subrectangles, and Game Porting Toolkit 4 **[Apple]** https://developer.apple.com/wwdc26/guides/metal/

---

## 2. Per-command overhead on Apple GPUs

### 2.1 Residency: `useResource` and `useHeap` versus residency sets
- The encoder methods "Require CPU overhead for each resource or heap, which scale up with each one you add" and "Apply to a single command encoder". Residency sets "Require minimal CPU overhead by aggregating allocations", "Can attach to a command queue with a single call", and don't track hazards **[Apple]** https://developer.apple.com/documentation/metal/mtlresidencyset.md
- `requestResidency()` asks Metal to "do as much preparatory work as it can" ahead of use; `endResidency()` releases it **[Apple]** same page.
- Metal attaches all of a queue's residency sets to a command buffer when you call `commit()` **[Apple]** same page.

### 2.2 Hazard tracking and dispatch types
- Classic Metal tracks hazards for tracked resources. MSC's manual warns that resources shared through top-level argument buffers make Metal "serialize the GPU execution of the compute dispatch and the vertex stage, even when no race condition exists" **[Apple]** MSC manual, "Top-level argument buffers and shader execution overlap" https://developer.apple.com/metal/shader-converter/
- **[Measured]** The serial compute dispatch type costs about 2 µs of GPU time per dispatch even for trivial work; the concurrent dispatch type in an unretained command buffer is about 0.4 µs (§0).

### 2.3 Fewer passes, argument buffers, ICBs, tile shaders
- With argument buffers tier 2, an argument buffer can reach an unlimited number of buffers, 1 M textures and 500 K samplers per stage on Apple9 and later **[Apple]** Feature Set Tables PDF.
- Metal 4 removes encoders by unifying compute, blit and AS work, by colour attachment mapping and by suspend/resume merging **[Apple]** https://developer.apple.com/videos/play/wwdc2025/254/
- M5 (Apple10): indirect command buffers can be encoded on the GPU, and depth, stencil, bias, clip, cull, winding and fill state can be set per draw inside an ICB, so "you dramatically reduce CPU overhead for large and dynamic scene graphs" **[Apple]** https://developer.apple.com/videos/play/tech-talks/111431
- Tile shaders and imageblocks exist on Apple4+. MSC pipelines can be combined with MSL fragment stages that use framebuffer fetch ("hybrid pipelines") **[Apple]** Feature Set Tables PDF; MSC manual "Creating hybrid pipelines".
- `setBytes` is limited to 4 KB, and "Metal may have to allocate a buffer to back the memcpy… For CPU-intensive scenarios, favor using a bump allocator instead" **[Apple]** MSC manual, "SetBytes functions".

### 2.4 What "kernel time" is
- `kernelStartTime` is "The host time, in seconds, when the CPU begins to schedule the command buffer". The difference to `kernelEndTime` is "how much time the kernel spends scheduling a command buffer". Both stay 0 until the GPU driver on the CPU schedules the buffer **[Apple]** https://developer.apple.com/documentation/metal/mtlcommandbuffer/kernelstarttime.md , https://developer.apple.com/documentation/metal/mtlcommandbuffer/kernelendtime.md
- Apple does not itemise what scheduling includes **[Inference]**. It most plausibly covers preparing and wiring the residency of every allocation attached to the buffer (queue residency sets plus `useResource`), patching the command stream, and waiting for driver resources. Two facts support this: Apple warns that large resources take time to prepare (§1.2), and the measured cold command buffer showed 4 ms of kernel time while warm ones showed 0.03 ms. A 310 ms kernel time per frame most likely comes from making title-memory-sized `bytesNoCopy` buffers resident, or from faults on pages that are not wired, not from command count. Test this by splitting the residency set and timing it with `requestResidency()`.

---

## 3. GPU characteristics (M5 Ultra = Apple10)

| Item | Value | Source |
|---|---|---|
| SIMD-group width | 32. Apple: "on all Apple GPUs, it is equal to 32". There is no API to widen it. `threadExecutionWidth` can report less for some kernels **[3rd]** | WWDC22 10159 https://developer.apple.com/videos/play/wwdc2022/10159 ; forum https://developer.apple.com/forums/thread/709208 ; **[Measured]** 32 |
| MSC wave size | "Wave size needs to be 32"; SM6.6 `WaveSize` is not supported | MSC manual feature matrix https://developer.apple.com/metal/shader-converter/ ; header `IRErrorCodeUnsupportedWaveSize` |
| Max threads per threadgroup | 1024 | Feature Set Tables PDF |
| Threadgroup memory | 32 KB per threadgroup, 16 B alignment; implicit imageblock 256 KB on Apple9+ | Feature Set Tables PDF |
| Occupancy model | registers and threadgroup memory come dynamically from L1 ("dynamic caching", second generation on M5); occupancy is throttled for register, L1 or threadgroup-memory pressure and memory back-pressure | https://developer.apple.com/videos/play/tech-talks/111431 |
| M5 per-core changes | "doubles FP16 and complex ALU execution speed", "Geometry throughput is also doubled", up to 30% more memory bandwidth, compression of shader-written textures (`MTLTextureUsageShaderWrite`) | https://developer.apple.com/videos/play/tech-talks/111431 |
| Compute forward-progress guarantees | **Apple11 only** (not M5) | Feature Set Tables PDF |
| Mesh shading | Apple7+. Payload 16,384 B (minus 16–32 B for some built-ins or debugger); max threadgroups per mesh grid 4,194,303 on Apple10; indirect mesh draws and ICB mesh draws Apple9+; incompatible with function pointers or ray tracing in the same render pipeline | Feature Set Tables PDF, footnotes 6, 10, 11. Per-threadgroup vertex and primitive output limits are in the MSL spec, not checked |
| Tessellation | classic Metal only ("Metal 3" column); MTL4 render encoders drop tessellation in favour of mesh shaders | Feature Set Tables PDF; https://developer.apple.com/documentation/metal/understanding-the-metal-4-core-api.md |
| Textures | 1D/2D/cube up to **32,768 px** on Apple10; 3D 2048; 2048 layers; texture buffers up to 256 M px | Feature Set Tables PDF; tech talk 111431 |
| Buffers | `maxBufferLength` 167 GiB on this machine | **[Measured]** |
| Sparse | sparse colour textures Apple6+; placement-sparse depth/stencil, buffers and textures Apple8+; sparse tile 16 KiB **[Measured]**; residency sets don't cover sparse resources | Feature Set Tables PDF; https://developer.apple.com/documentation/metal/mtlresidencyset.md |
| Depth/stencil | Depth16Unorm, Depth32Float, Stencil8, Depth32Float_Stencil8, X32_Stencil8. **Depth24Unorm_Stencil8 is not in the Apple-family table and is unsupported here** | Feature Set Tables PDF; **[Measured]** `depth24Stencil8PixelFormatSupported = NO` |
| BC formats | all Apple9+ GPUs; all Apple7/8 Macs | Feature Set Tables PDF, footnotes 2 and 9 |
| Depth bounds test, sampler min/max reduction, LOD bias, MSAA 8× | Apple10 | Feature Set Tables PDF |
| Counter sampling | Apple silicon samples at **stage boundaries only** (start and end of vertex and fragment stages, and of compute and blit passes), not between draws or dispatches. MTL4 adds `writeTimestamp(granularity:)` into counter heaps | https://developer.apple.com/documentation/metal/sampling-gpu-data-into-counter-sample-buffers.md ; https://developer.apple.com/documentation/metal/mtl4timestampgranularity.md ; **[Measured]** |
| Counter sample buffer limits | 32 KB length, 32 buffers | Feature Set Tables PDF |

Relative GPU scale, from Apple's own numbers:

| Chip | GPU cores | Bandwidth | Apple claim | Source |
|---|---|---|---|---|
| M4 Pro | up to 20 | 273 GB/s | – | https://www.apple.com/newsroom/2024/10/apple-introduces-m4-pro-and-m4-max/ |
| M4 Max | up to 40 | 546 GB/s | – | same |
| M5 Pro | up to 20 | 307 GB/s | graphics up to 20% over M4 Pro | https://www.apple.com/newsroom/2026/03/apple-debuts-m5-pro-and-m5-max-to-supercharge-the-most-demanding-pro-workflows/ |
| M5 Max | 32 or 40 | 460 / 614 GB/s | 20% over M4 Max in the March release, "up to 50 per cent" in the August Mac Studio release (sources disagree) | same; https://images.apple.com/au/newsroom/2026/08/apple-introduces-new-mac-studio-with-m5-max-and-m5-ultra/ |
| M5 Ultra | 64 or **80** (two M5 Max) | 1.2 TB/s | "up to 1.8x faster graphics than the prior generation" (M3 Ultra, also 80 cores) | https://www.apple.com/mac-studio/specs/ ; August release above |

Scaling rule **[Inference]**: for throughput-bound GPU work, M5 Ultra 80-core ≈ 4× core count × ~1.2 per core ≈ **4.5–5× an M4 Pro 20-core** (≈6× a 16-core M4 Pro), and ~4.4× in bandwidth. For latency-bound streams of tiny, serialised dispatches (§0), expect **~1×**: more cores do not shorten a chain of 2 µs dependencies.

---

## 4. Metal Shader Converter 4.x (installed: 4.0.3)

Changelog **[Apple]**, MSC manual https://developer.apple.com/metal/shader-converter/ :
- **4.0:** 2D compute derivatives; **NaN/Inf optimisation enabled by default**. "Prior to Metal shader converter 4.0, this optimization was disabled"; restore with `IRCompatibilityFlagDisableNanInfOptimization` or `--disableNanInfOptimization`, "selectively to shaders known to be sensitive".
- **3.1:** the library on iOS. **3.0:** function constants, framebuffer fetch, intersection function buffers (Apple9, OS 26); non-array texture types by default (`IRCompatibilityFlagForceTextureArray` restores arrays).
- **2.x:** debug info, globally coherent memory (macOS 15), `SV_CullPrimitive`, ray generation as compute.

Options that affect generated code or layout (header `metal_irconverter.h`, v4.0.3):
- `IRCompilerSetCompatibilityFlags`: `BoundsCheck`, `VertexPositionInfToNan`, `TextureMinLODClamp`, `SamplerLODBias`, `PositionInvariance`, `SampleNanToZero`, `TexWriteRoundingRTZ`, `Suppress2DComputeDerivativeErrors`, `ForceTextureArray`, `DisableNanInfOptimization`, `EnsureTGMemoryCoherency`. "These flags, however, carry a performance cost… Always use the minimum set… By default, all compatibility flags are disabled" **[Apple]** manual, "Codegen compatibility flags".
- `IRCompilerSetMinimumGPUFamily` (Apple6–**Apple10**, Metal3) and `IRCompilerSetMinimumDeploymentTarget`: "may be able to produce more optimal output when targeting newer GPU families and operating system versions" **[Apple]** manual. **Set Apple10 and macOS 27** for this one machine **[Inference]**.
- Binding: an explicit root signature (root constants, 64-bit root pointers, descriptor tables of three `uint64` entries: GPU address, texture ID, flags) or an automatic linear layout. Linear "avoids one level of indirection" and "may provide a performance advantage". Argument-buffer access "may result in higher register pressure, reducing theoretical shader occupancy" **[Apple]** manual, "Binding model" and "Performance Tips". Unbounded arrays need root signatures **[Apple]** manual.
- `IRCompilerSetValidationFlags`: `ValidateRawRootResources`, `ValidateAllResourcesBound`, **`ValidateDXIL`**. Root-signature validation "doesn't affect Metal IR runtime performance" and can be disabled once verified **[Apple]** header and manual.
- Stage-in generation mode (Metal vertex fetch or a separate stage-in function), dual-source blending, sample mask, depth feedback, function-constant and framebuffer-fetch register spaces **[Apple]** header.
- Geometry and tessellation emulation through mesh shaders: `IRRuntimeNewGeometryEmulationPipeline` / `…TessellationEmulationPipeline` and draw helpers. The 4.0.3 runtime header also has **Metal 4 variants** (`IRRuntime4Draw…GeometryEmulation(mtl4renderencoder_t, mtl4argumenttable_t, …)`) **[Apple]** `metal_irconverter_runtime.h`.

DXIL quality and validation:
- "Metal shader converter transforms IR directly based on its input. Suboptimal input IR influences the output… Always use the best possible input IR… avoid intermediate tools that transform the input IR from other formats" **[Apple]** manual, "Input IR quality influences output IR performance". Treat MSC as a translator, not an optimiser. Hand-generated DXIL from GFX10 should be pre-optimised (for example through an LLVM `-O3` pipeline that keeps DXIL legal) **[Inference]**. DXIL validation is opt-in through `IRCompilerValidationFlagValidateDXIL` **[Apple]** header. The Metal back-end compiler still optimises the resulting AIR when the pipeline is built **[Inference]**.
- Not supported: `SV_ViewID`, denorm mode, VRS, sampler feedback, pack/unpack intrinsics, wave size other than 32, `SV_StencilRef`, `minLODClamp` with texture read. 64-bit atomics are "Limited" **[Apple]** manual feature matrix.
- Each `IRCompiler` instance is not reentrant; use one per thread **[Apple]** manual.

Runtime header per-draw CPU cost **[Apple]**, header lines ~900–990:
- `IRRuntimeDrawPrimitives` and `IRRuntimeDrawIndexedPrimitives` are inline wrappers that add **two `setVertexBytes` calls per draw** (`IRRuntimeDrawParams` at bind point 4 and a `uint16` at bind point 5) before the real draw. Indirect variants do one `setVertexBuffer` and one `setVertexBytes`. The cost is small, but on classic Metal `setBytes` may allocate (manual). With MTL4 those parameters go through an argument table or a bump allocator **[Inference]**.
- Residency is still the app's job: "inform Metal of all resources referenced through the top-level Argument Buffer via useResource… or useHeap" (classic) **[Apple]** manual. Under MTL4, residency sets replace this.
- Recommended argument-buffer pattern: a per-frame bump allocator in an `MTLBuffer`, "For the best frame encoding performance" **[Apple]** manual.

---

## 5. MetalFX

| Effect | Inputs | Family | Source |
|---|---|---|---|
| Spatial | colour only | Apple3+ | https://developer.apple.com/documentation/metalfx.md ; Feature Set Tables PDF |
| Temporal (upscale + AA) | linear colour, depth, motion vectors (+ scale), jitter offset, **exposure** (a hint; `MTLFX_EXPOSURE_TOOL_ENABLED` debugger), optional reactive mask; dynamic input size supported; "should not set the maximum scale to higher than 2x… if it is not needed" | Apple7+ | https://developer.apple.com/videos/play/wwdc2025/211/ |
| Frame interpolation | colour N and N-1, depth, motion, optional UI texture; can share the scaler; "Try to have at minimum 30 frames per second before interpolation"; you handle pacing | Apple5+ | same |
| Denoised upscaling | temporal inputs plus world-space normals, diffuse albedo, specular albedo (with Fresnel), linear roughness; optional hit distance, strength mask, transparency overlay | Apple9+ | same |
| macOS 27 additions | redesigned **neural temporal upscaler** using the Neural Engine and GPU Neural Accelerators (M5 Pro/Max named); subrectangle processing; motion vector input "to save preprocessing time"; distortion fields | – | https://developer.apple.com/wwdc26/guides/metal/ ; https://developer.apple.com/metal/whats-new/ |

- MTL4 variants exist (`MTL4FXTemporalScaler`, `MTL4FXFrameInterpolator`, `MTL4FXTemporalDenoisedScaler`) **[Apple]** https://developer.apple.com/documentation/metalfx.md
- Apple publishes no per-pass GPU cost.
- **Substituting for the game's FSR2/FSR3** **[Inference + 3rd precedent]**: FSR2 needs the same inputs (colour, depth, motion vectors, jitter, exposure, reactive mask), so recognising the FSR dispatch sequence by shader hash and redirecting its bound resources into an `MTLFXTemporalScaler` is feasible. The emulator would need to find the input and output textures and jitter from the first FSR pass's constant buffer, skip the remaining FSR passes, and match motion-vector scale and sign and depth convention. Precedent: CrossOver and GPTK route DLSS to MetalFX ("DLSS powered by MetalFX… only enabled for D3DMetal and DXMT") **[3rd]** https://codeweavers.helpjuice.com/en_US/advanced-settings-in-crossover-mac-26 . FSR3 frame generation could map to MetalFX frame interpolation, but pacing and UI separation then become the emulator's job.

---

## 6. Rosetta 2

- **Timeline:** "Rosetta… will be available through macOS 27 — as a general-purpose tool for Intel apps… Beyond this timeframe, we will keep a subset of Rosetta functionality aimed at supporting older unmaintained gaming titles, that rely on Intel-based frameworks" **[Apple]** https://developer.apple.com/documentation/apple-silicon/about-the-rosetta-translation-environment.md . The developer news post (September 1, 2026) says: "macOS 27: Final release to support Rosetta — Intel-only apps will no longer run on Mac computers with Apple silicon after this update" **[Apple]** https://developer.apple.com/news/?id=w5ngl9k2 . macOS 26.4+ warns users when they launch a Rosetta app **[3rd]** https://www.macrumors.com/2026/02/16/macos-tahoe-26-4-rosetta-2-warnings . Apple has not defined what the post-27 "gaming subset" contains, or whether a non-App-Store emulator host would qualify. Treat the x86_64 host as living on borrowed time.
- **Mixing architectures:** "The system prevents you from mixing arm64 code and x86_64 code in the same process. Rosetta translation applies to an entire process" **[Apple]** same page.
- **ISA:** "Rosetta translates all x86_64 instructions, including ones from the AVX and AVX2 instruction set, but it doesn't support running AVX512" **[Apple]** same page. **[Measured]** By default CPUID and `hw.optional.*` report **no AVX, AVX2, FMA, F16C, BMI1/2 or LZCNT**; `ROSETTA_ADVERTISE_AVX=1` makes them all report 1 (AVX-512 stays 0). The Go runtime notes the same hiding **[3rd]** https://golang.google.cn/src/internal/cpu/cpu_x86_darwin.go?m=text . A Zen 2 console title compiled for AVX2 runs those instructions anyway, since it does not check CPUID; only the emulated CPUID matters **[Inference]**.
- **JIT:** Rosetta translates apps "that contain just-in-time (JIT) compilers" **[Apple]** same page. Code the loader maps itself, rather than code dyld loads, is presumably translated at run time rather than ahead of time **[Inference, unverified]**.
- **Speed:** Apple publishes no numbers. The 2020 M1 Geekbench comparison put translated code at ~78–79% of native **[3rd]** https://mjtsai.com/blog/2020/11/16/performance-of-rosetta-2-on-apple-m1 . **TSO:** Apple silicon has a hardware TSO mode used for translated code; a 2023 study measured TSO ~9% slower than the Arm ordering on M1, and a 2026 ASPLOS paper argues TSO can match the Arm model **[3rd]** https://link.springer.com/chapter/10.1007/978-3-031-42785-5_10 , https://www.cs.tau.ac.il/~mad/publications/asplos2026-TSO.pdf
- **Page size:** **[Measured]** a translated process sees 4 KiB (`getpagesize`, `vm_page_size`) while `vm_kernel_page_size` = 16 KiB, and `mprotect` works at true 4 KiB granularity. Forums disagree on this point **[3rd]** https://github.com/giampaolo/psutil/issues/1885 , https://developer.apple.com/forums/thread/678445
- **Faults and signals:** **[Measured]** ~20 µs per handled write fault (signal + `mprotect`) translated, versus ~5 µs native. Mach exception port cost was not measured, and Apple documents none.
- **Native-side escape hatch (3rd, forum only):** an arm64 process can reserve low 32-bit addresses (for example 0x7ffe0000) with the Xcode 27 "Cross-architecture Compatibility Framework" capability (`com.apple.developer.cross-architecture-support`, paid teams) and `-pagezero_size 0x4000`, according to an Apple DTS engineer https://developer.apple.com/forums/thread/845976?answerId=907167022 . It is not in Apple's entitlement reference https://developer.apple.com/documentation/bundleresources/entitlements.md . It is relevant if the host ever moves to arm64 with its own x86 translator.

---

## 7. Memory tricks on macOS

| Technique | Notes | Cost |
|---|---|---|
| `mprotect` + SIGSEGV/SIGBUS handler | works at 4 KiB under Rosetta | **[Measured]** 20 µs/fault translated, 5 µs native; `mprotect` of 128 MiB 1.4 ms translated |
| Mach exception ports | possible, but in a translated process Rosetta sits in the delivery path | not measured; no Apple data |
| `mach_vm_region(VM_REGION_EXTENDED_INFO)` | `pages_dirtied`, `pages_resident`, `pages_reusable` per region **[Apple/XNU]** https://raw.githubusercontent.com/apple-oss-distributions/xnu/main/osfmk/mach/vm_region.h | **[Measured]** 0.25 ms per 128 MiB region, but only region totals |
| `mach_vm_page_range_query` | per-page dispositions including `VM_PAGE_QUERY_PAGE_DIRTY` **[XNU]** https://raw.githubusercontent.com/apple-oss-distributions/xnu/main/osfmk/mach/mach_vm.defs | **[Measured]** 0.22 µs per page (17 ms per 128 MiB at 4 KiB) |
| Dirty-bit reset | no user API found; `MADV_FREE_REUSABLE`/`REUSE` did not clear it **[Measured]**. "Dirty" means dirty since the page was populated, not since the last frame, so it is useless for per-frame write tracking **[Inference]** | – |
| `vm_copy` / `mach_vm_remap(copy=TRUE)` copy-on-write snapshot | a snapshot plus later comparison or COW-fault detection is possible (declarations at the XNU link above); each first write to a COW page costs a kernel fault | not measured |
| `MADV_FREE_REUSABLE` / `MADV_FREE_REUSE` / `MADV_ZERO` | in the SDK `sys/mman.h` | – |
| `mincore` | residency only, not dirtiness | – |
| Sharing between x86_64 and arm64 processes | `mach_make_memory_entry_64` + `mach_vm_map`, or `shm_open` + `mmap`; offsets and sizes must be 16 KiB-aligned because the kernel page is 16 KiB **[XNU + Measured]**; also `mach_vm_remap_new` | cheap: same physical pages |
| Metal over title memory | `newBufferWithBytesNoCopy` needs "A page-aligned pointer" and length, inside "a single virtual memory (VM) region" **[Apple]** https://developer.apple.com/documentation/metal/mtldevice/makebuffer(bytesnocopy:length:options:deallocator:).md ; **[Measured]** a 4 KiB-aligned pointer was accepted in both arches | GPU access to such pages needs residency (see §2.4) |
| Large pages | `VM_FLAGS_SUPERPAGE_SIZE_*` exists in the headers but **fails on Apple silicon** **[Measured]** | – |

---

## 8. Fast I/O and compile caches

- `MTLIOCommandQueue` (macOS 13+) "load[s] assets from the file system directly into GPU resources" (buffers and textures), with codecs zlib, LZFSE, LZ4, LZMA and LZBitmap, and a limit of 8,192 I/O commands per buffer **[Apple]** https://developer.apple.com/documentation/metal/mtliocommandqueue.md , https://developer.apple.com/documentation/metal/mtliocompressionmethod.md , Feature Set Tables PDF. **[Measured]** It works under Rosetta. Its value is limited for an emulator whose textures are detiled from title memory rather than read from files **[Inference]**.
- `MTLBinaryArchive` (macOS 11+) stores pipeline descriptors with compiled GPU code: add render, compute, mesh or tile pipelines, then `serialize(to:)` **[Apple]** https://developer.apple.com/documentation/metal/mtlbinaryarchive.md
- The Metal 4 equivalents are `MTL4PipelineDataSetSerializer`, `metal-tt` and `MTL4Archive`, with lookup misses on OS or GPU changes (§1.3) **[Apple]** https://developer.apple.com/videos/play/wwdc2025/254/ . For a single fixed machine and OS, harvesting every pipeline once and shipping a local archive removes first-use stalls. The archive must be rebuilt after each OS update **[Inference]**.

---

## 9. Not confirmed or contradictory
- Exact per-threadgroup mesh output limits (vertices and primitives): not checked in the MSL spec.
- Whether ICBs can be executed inside MTL4 encoders on macOS 27: not checked.
- What counts as Rosetta's post-27 "gaming subset": not defined by Apple.
- M5 Max graphics uplift: Apple's March and August releases differ (20% vs 50%).
- Rosetta page size: forums disagree; the 4 KiB/16 KiB split here is measured on this machine.
- No WWDC26 or macOS 27 change to command encoding, residency or MSC was found. The installed MSC (4.0.3) is newer than the web page's "4.0 beta" download label.
