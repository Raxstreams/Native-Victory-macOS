# A. Where the host's CPU time goes in a world frame (native Metal path)

Tree: `<repo>/`, branch `integration` at `8de1cd37`. I read the code and did not run anything.
Paths are relative to the repo root. Each claim is tagged:
- **[V]**: verified in the code at the cited line.
- **[I]**: inferred from the code, not measured.
- **[D]**: what the docs say.

The M4 Pro figures (565 ms frame, 471 ms with the lock held, 251 ms of re-mirroring) come from upstream PR 437. That PR is **not in this tree**: `git log` has no trace of it, and nothing here measures how long the host lock is held. So I could not see how it measured "host lock held".

---

## 0. The shape in one paragraph

Every Direct3D 12.X method the title calls is a bridged COM method table. Each call goes straight into Rust, and almost every one takes **one process-wide mutex**, `TITLE` (`crates/victory-gpu/src/native/glue.rs:28`, `with_title` at `:64`, `with_list` at `:158`). Lists are *recorded* into host-side `Cmd` vectors under that lock. At `ExecuteCommandLists`, the submission is pushed into a CPU-side FIFO per queue (`hold.rs`). Whatever may run is then *prepared* and *encoded into Metal* synchronously, still under `TITLE`, by whichever thread pumped the FIFO: the submitting title thread, a title thread polling a fence, or the 1 ms timer thread.

Preparing a command means re-mirroring the descriptor tables, resolving title addresses, filling argument buffers and promoting typed views. Encoding means one encoder per pass, an order fence between all encoders and a command buffer per piece. Texture coherence (probes, uploads, copy-back) runs under the same lock. Only the whole-texture read, hash and detile step is moved off it, onto 6 threads. Nothing else on the GPU path runs in parallel. On a 36-core machine, the host is effectively one core, running x86-64 code under Rosetta, Metal driver included.

---

## 1. One frame, end to end

### 1.1 How calls arrive
- **[V]** Title code calls bridged method tables. `object::answer` / `object::set_bridge` are set from `apps/victory/src/native_run.rs` (doc: `docs/native-host.md:27`). On macOS, the list methods in `crates/victory-gpu/src/list.rs` forward to `native::glue::*`: draws at `list.rs:1839`, `:1850`, root arguments at `:1911-1947`, indirect at `:2084`. The queue (`queue.rs:164` submit, `:775` present), fence (`fence.rs:114-154`) and descriptor calls (`descriptor.rs:567`, `:734`) forward the same way.
- **[V]** Commands are **recorded into host lists, then replayed at submission**. `NativeList` keeps `cmds: Vec<Cmd<B>>` (`native/list.rs:1482`). A `Cmd::Draw` captures a full copy of the state:
  - a cloned `root` `Vec<Option<Root>>`, whose constants are themselves a `Vec<u32>`;
  - cloned heap and target `Rc`s;
  - the vertex buffers collected from a `BTreeMap` (`native/list.rs:2004-2035`).

  A `Cmd::Dispatch` is built the same way.
- **[V]** Every recording call takes `TITLE` and then the list's own mutex (`glue.rs:158-170`). Examples:
  - `draw` at `glue.rs:1915-1965`;
  - `root_table` at `:2164`;
  - `set_heaps` at `:2178`;
  - `targets` at `:812`, which can make a Metal texture view per render-target view (`textures.rs:1518-1560`, cached per texture).
- **[V]** At record time a draw also resolves its pipeline. It does a `HashMap` lookup by pipeline object (`glue.rs:1003-1043`). On a miss it looks up `console_pipes` by `(key, TargetFormats.clone())`, which clones a `Vec` on each draw.

### 1.2 Submission (`ExecuteCommandLists`) — `glue::submit`, `glue.rs:175-236`
1. **[V]** It takes the global `ORDER` mutex (`:181`). Submissions are fully serialised across all queues and threads.
2. **[V]** Under `TITLE` (`:199-205`), and only with the texture budget on, it runs `keep_named`, which **snapshots every list**: `TitleList::segments` clones each `Cmd`, so thousands of `Rc`s and `Vec`s (`title.rs:119-125`, `list.rs:1554-1560`). It then runs `sync_jobs` (texture probes; §2.3).
3. **[V]** Without the lock (`:206-210`), `textures::prepare` reads, hashes and detiles changed textures. It spawns 5 scoped threads per batch, per submission (`textures.rs:2357-2380`). The **submitting thread waits** for this step while it holds `ORDER`.
4. **[V]** It takes `TITLE` again for each batch and runs `sync_apply`, which uploads with `replaceRegion` (`textures.rs:2117-2236`, upload at `:2189`).
5. **[V]** Under `TITLE` (`:212-235`) it:
   - marks textures the GPU wrote;
   - takes a **second snapshot of the lists** (`:223`);
   - runs `submit_synced` (`title.rs:429-436`): segments go into the `Held` FIFO, then `pump()` runs.
6. **[V]** `Title::pump` (`title.rs:479-568`) runs `Held::pump` (`hold.rs:139-205`). For each queue head whose memory-value waits and fence waits hold, it calls `run`, which calls **`NativeHost::execute`** (`title.rs:528`). This is all the per-command CPU work (§2), still under `TITLE`.
7. **[V]** `NativeHost::execute` (`native/host.rs:2737-3220`):
   - `follow_title_pages()` (`:2745`);
   - for every command, `prep()` (`:2822`, body at `:2545-2733`) and `note_written` for dispatches (`:2834`);
   - groups commands into passes (`:2886-2907`; consecutive draws with the same target `Rc`s form one render pass, consecutive dispatches one compute pass);
   - builds `Pass`/`Draw`/`Dispatch` vectors (`:2923-3172`);
   - calls `backend.submit_passes` (`:3174`).
8. **[V]** `Metal::submit_passes` (`crates/victory-metal/src/gfx.rs:1571-1802`):
   - one `MTLCommandBuffer` (split only if `VICTORY_PASSES_PER_BUFFER` > 0; default 0, `metal.rs:76`);
   - `encodeWaitForEvent` for waits, plus the queue's **order event**, so each command buffer waits for the previous one on its queue (`:1599-1610`);
   - one encoder per pass, with `waitForFence`/`updateFence` on a single order fence, so every encoder waits for the one before (`:3085-3089`, `:3142-3145`, `:3393-3397`, `:3726-3729`);
   - fence signals, a completion handler block, then `commit` (`:1792`).

### 1.3 Present
- **[V]** `PresentX` (`queue.rs:674-780`) calls `glue::present` (`glue.rs:723-761`), then `Title::present` (`title.rs:625-643`). That pushes a `Present` item into the queue's FIFO behind held work and pumps. When reached, `try_present` (`victory-metal/src/present.rs:326-`) runs. It is non-blocking:
  - a drawable is requested on its own thread (`present.rs:286-293`);
  - `try_recv`, and the present stays at the head of the FIFO and is retried if no drawable is ready (`:339-346`);
  - vsync is off (`present.rs:225`, `setDisplaySyncEnabled: false`).
- **[V]** Every 64 presents the frame log line is written (`queue.rs:691`, `glue.rs:1432-1471`).

### 1.4 Threads and locks
| Thread | What it does under `TITLE` | Evidence |
|---|---|---|
| Title threads (any number) | Every list call, every descriptor create or copy (one lock per descriptor), queue signal and wait, fence poll and wait, present, and the whole encode of anything they pump | `glue.rs:64-170`, `:238-295`, `:959` |
| "victory native host" timer | Every **1 ms**: `pump()` (may encode a piece), `completed()` over every fence, `copy_back()` | `glue.rs:105-155`, `title.rs:381-391` |
| `fence_wait` callers | Spin every 200 µs, each turn takes `TITLE` and pumps | `glue.rs:281-295` |
| "victory texture scan" | `blake3` of every watched texture, round after round, **not** under `TITLE` (own `WATCH` mutex) | `textures.rs:738-797` |
| "victory texture read" ×5 | Whole-texture read, hash, detile during submit, not under `TITLE` (submitter holds `ORDER`) | `textures.rs:2357-2380` |
| "victory drawables" | `nextDrawable` | `present.rs:286` |
| Metal completion handlers | `landed`/`Owed` bookkeeping, own mutexes | `gfx.rs:1757-1791` |
| Prewarm and pipeline-compile workers | Shader translation and pipeline compile (not per frame once warm) | `pipeline.rs:143`, `metal.rs:606-619` |

Other locks taken on the hot path:
- `PoolTable` mutex: on every `resolve` (`memory.rs:105-140`), every `generation()` (`:209`), and every `take_released` (`:244`), which `prep` and `resolve` call per command (`host.rs:2561`, `:369`).
- `descriptor::VIEWS` mutex: on every `descriptor::view()` (`descriptor.rs:633-642`).
- `WATCH` mutex, and the list mutex.

**What is serial:** everything from recording to `commit`, for every queue. **What could run in parallel but doesn't:**
- recording by different title threads (lists are independent);
- prep and encode of different queues' submissions;
- texture probes and uploads;
- copy-back;
- page-table rebuilds.

On the GPU, the order event and fence make every pass of a queue serial (§2.6).

---

## 2. Recurring work: trigger, frequency, complexity

Rough counts for one world frame, M4 Pro, PR 437:
- about 8,200 dispatches and 4,300 draws;
- about 30 submissions ([D] `native-host.md`, "Texture sync without the host's lock");
- about 93,000 mirrors;
- about 40,000 descriptor records rewritten with plain stores ([D] ROADMAP §2).

### 2.1 Descriptors: mirroring and "re-mirroring"
- **What a record is.** [V] A descriptor slot in title memory holds 12 bytes, `[VIEW_TAG, index, generation]`. They point into a global, **interned** `VIEWS` table (`descriptor.rs:535-568` record, `:633-642` view). Identical views share one index. So a copied or re-stored record is the same 12 bytes, and "has it changed" is a 12-byte compare.
- **Device-call path.** [V] `Create*View` calls `record()` then `glue::mirror(handle)` (`descriptor.rs:567`). `CopyDescriptorsSimple` loops `glue::mirror` once per descriptor, **taking `TITLE` once per descriptor** (`descriptor.rs:720-737`). `glue::mirror` (`glue.rs:959-993`) may `realize` a texture, then calls `NativeHost::mirror`.
- **Plain-store path ("re-mirroring").** [V] It runs for each command at `prep`, in `remirror_tables` (`host.rs:1659-1704`, called at `:2588` and `:2641`). For every root table the command binds, it reads the span's records with `table_records`. The span is at least `TABLE_CHECK = 16` entries, more if the shader's metadata says so (`:1528`, `:1587-1589`, `:3290-3309`). The read is **one `mach_vm_read_overwrite` system call per table** (`host.rs:1594-1602`, `native/mod.rs:58-83`). Each record is compared with `heap.mirrored[index]`, a `HashMap<usize, [u8;12]>` (`list.rs:139`), and with `pending_mirror`. A changed record calls `mirror()`.
  - There is no deduplication across commands. The same (heap, span) is read and compared again for every draw and dispatch that binds it. That includes each record of an `ExecuteIndirect`, which is its own `Cmd` (§2.7).
- **Cost of one `mirror()`** (`host.rs:1350-1524`), [V] for the steps, [I] for the weights:
  - a linear search over heaps (`:1351`);
  - `descriptor::view()`: the `VIEWS` mutex and a clone of the view;
  - writes to the stride and view-address side tables if they exist (`:1360-1369`);
  - `decode` against the `resources` map;
  - for buffers: `resolve` (the `PoolTable` mutex plus a `BTreeMap` walk, which is linear in mappings crossed, `memory.rs:114-140`), and on failure `title_alias` (a mapping-signature hash, maybe a new no-copy `MTLBuffer`, `host.rs:486-577`);
  - for 2D and 2D-array textures with a description: **`create_texture_view` = `newTextureViewWithPixelFormat:…` every time** (`host.rs:1491`, `gfx.rs:1366-1409`; `descriptors.rs` `texture_view` always returns `mips: Some`, `:236-253`);
  - for samplers: `create_sampler`, a linear search over every sampler made (`gfx.rs:1516-1527`);
  - then `heap_entry` (`gfx.rs:580-661`): a volatile write of 3 words, `refs` and `alloc_counts` `HashMap` updates, and **residency-set changes**:
    - a new allocation (count 0→1) does `addAllocation` and marks the set dirty;
    - an allocation whose count drops to 0 does `removeAllocation` **and an immediate `set.commit()`** (`gfx.rs:653-656`).

    A texture-view entry's allocation is the view object itself, new on every mirror. So [I] **every re-mirror of a texture entry adds one allocation and removes another, which costs a residency-set commit (a driver call) per mirror.**
  - finally `record_at(handle)`: **one more `mach_vm_read_overwrite`** to store the record (`host.rs:271-275`, `:1517`).
  - [D] 251 ms / 93,000 ≈ 2.7 µs per mirror on the M4 Pro.
- **Promotion of typed views.** [V] `materialize_typed_buffers` (`host.rs:1710-1776`) runs per command when a bound shader uses `TypedBuffer`. It drains pending bits in the bound spans and calls `write_typed_buffer`, which makes or reuses an `MTLTexture` buffer view, cached by `VICTORY_TYPED_VIEW_CACHE` (`gfx.rs:1156-`; [D] 6,100–6,400 promotions per frame before the cache, about 7 ms per frame after). Every re-mirror of a buffer entry clears its typed view, so it is promoted again.
- **Other per-command reads of tables.**
  - [V] `note_written` (`host.rs:1556-1582`), per dispatch: another `safe_read` per table and a decode of every view (`VIEWS` mutex).
  - [V] `resources_named` (`host.rs:1607-1648`): the same again, only with the texture budget on (`names_wanted`).
- **Following title pages.** [V] `follow_title_pages` (`host.rs:606-656`) runs once per pool-table generation change, at `execute`. It walks every heap's `title_views` and hashes the mapping signature of every distinct range (`memory.rs:187-205`, the `PoolTable` mutex plus a walk over every 64 KiB mapping crossed; a 174 MB view is about 2,700 mappings). [D] about 3 ms per look before the per-look cache.

### 2.2 Root arguments, page tables, view pairs (per command)
- **[V]** `translated_args` (`host.rs:1780-1869`):
  - allocates a `Vec<u32>` of user-data dwords per command;
  - calls `resolve(a, 1)` per root view (`PoolTable` mutex) and `root_view` via `mapping_at` (the mutex again);
  - pushes `Rc` buffers.
- **[V]** `memory_args` and `memory_table` (`host.rs:1995-2011`, `:1904-1924`). If `PoolTable::generation()` changed since a heap's page table was built, the table is **rebuilt from scratch**:
  - `mapping_list()` copies every mapping out of the `BTreeMap` (`:1971-1991`, `memory.rs:233-241`);
  - `addr::build` walks **every 64 KiB page of every mapping** (`addr.rs:133-170`), with a linear `Pairs::pair` search over up to 255 keys per page (`addr.rs:84-`);
  - the result goes into a **new Metal buffer** (`Pages::new`, `addr.rs:256-258`).
  - [I] With 7–13 GB of title memory that is 110k–200k pages per rebuild per heap. [D] "world streaming makes [pool table changes] all the time" (`host.rs:1389-1391` comment). **How many rebuilds a world frame triggers is not known.** It is cheap to measure: count `memory_table` misses.
- **[V]** `write_pairs` (`host.rs:1937-1961`) rewrites every view pair of a heap whenever the pairs' epoch changed.
- **[V]** `resolve_span` for each vertex and index buffer (`host.rs:393-413`), `resolve_or_alias` for indirect, count and blit ranges: the `PoolTable` mutex each, and `forget_released()` each (`:369`, `:396`, `:2561`).

### 2.3 Texture synchronisation (per submission, about 30 a frame)
In `Title::sync_jobs_within` (`textures.rs:1994-2020`), under `TITLE` [V]:
- `release_placed`, `take_wanted`, `give_up_covered`, `keep_to_budget`;
- `upgrade_trimmed_textures`: on every pool generation change, walks every trimmed texture and queries the pool table (`:2060-2114`);
- **`probe_round` twice**: hot textures, then blank ones, each with a **2 ms budget and at least 32 probes** (`PROBE_BUDGET` at `:881`, `MIN_SYNC_HOT` at `:883`).
- [D] That is up to about 4 ms × 30 submissions, **over 100 ms a frame**. Measured: 28 ms (hot) + 81 ms (blank) + 94 ms (upload) per second of world at about 1.7 fps (`native-host.md`, "Texture sync without the host's lock").

Each probe [V] is up to 8 × 256-byte samples, plus one per mip, read through `safe_read` and `PoolTable::read_mapped_with` (system calls), and hashed with `blake3`. Up to 18,900 hot keys were seen ([D]).

The rest of the sync:
- **[V]** Whole reads run off the lock (`prepare`), but the submitter waits. [D] 840 MiB a second read, 680 of those textures unchanged; `mach_vm_read_overwrite` scales about 2× on 6 threads.
- **[V]** Uploads go through `replaceRegion` under `TITLE` (`gfx.rs:1446-1479`, from `sync_apply`). The CPU detiles first (`detile_changed`, `textures.rs:456`, `victory_formats::texture::Layout::walk`).
- **[V]** The scanner thread hashes every watched texture continuously, off the lock (`textures.rs:738-797`). It costs a core and memory bandwidth, not lock time.
- **[V] Copy-back** (`textures.rs:1219-1313`), on by default (`VICTORY_TEXTURE_BACK`). It runs from `completed()` and `fence_value()` (`title.rs:381-402`), so from the 1 ms timer and every fence poll, under `TITLE`. Per written UAV texture up to 4 MiB, it does:
  - a read and `blake3` of title memory;
  - `getBytes` of the host texture and a retile;
  - a second hash and a memcpy.

  [D] 22 textures in a world run, "no measurable cost".

### 2.4 Residency
- **[V]** On a Mac with ≥32 GB (the M5 Ultra), the mode is a set per descriptor heap and pool buffers named per encoder; no pool set (`metal.rs:243-250`). The queue is "ordered" (`metal.rs:494-501`).
- **[V]** Per command buffer, each heap's set is committed if dirty, then `useResidencySet` (`gfx.rs:718-739`). Per mirror, there is the immediate remove-commit described in §2.1.
- **[V]** Per dispatch and per draw, `useResource` for every pool buffer the command names: root views, page tables, vertex, index, indirect and count buffers (`gfx.rs:3124-3129`, `:3540-3560`, `:3575-3581`, `:3609-3615`, `:3703-3709`). `make_resident` returns at once without pool sets (`metal.rs:547-550`).
- [D] Using `useResource` instead of heap sets "cost the kernel about 155 ms per drawing render pass" (`metal.rs:234`).

### 2.5 Pipelines and shaders
- **[V]** Per draw and dispatch at record time: `HashMap` lookups (§1.1). Translation and compile only on a first bind (prewarm, frame budget, `glue.rs:1011-1043`). Not a steady-state cost once the caches are warm.

### 2.6 Encoders, passes, command buffers
- **[V]** A pass ends whenever the next draw's target `Rc`s differ, whenever a draw is followed by a dispatch or the reverse, at blits and clears (`host.rs:2755-2771`, `:2886-2907`), and whenever a command is dropped between two of a kind (`cut`).
- **[V]** Each render pass builds a new `MTLRenderPassDescriptor` and a render encoder. **If any draw in it is indirect, a separate compute encoder for the gates goes before it** (`gfx.rs:3314-3353`).
- **[V]** Per draw, the state is set again with no deduplication: pipeline, cull mode, winding, fill mode, depth clip, depth bias, depth-stencil state, stencil reference, blend colour, viewport, scissor, `setVertexBytes`/`setFragmentBytes` of the argument buffer, heap buffers for both stages, `useResource`s, and draw arguments with `setVertexBytes` (`gfx.rs:3439-3725`). That is about 20–30 Objective-C messages per draw.
- **[V] Order:** with heap sets, every command buffer waits for the previous one on its queue (order event), and **every encoder waits for the previous encoder's fence** (`gfx.rs:1595-1611`). The GPU therefore runs a queue's passes strictly one after another. [I] This is a GPU-time cost, not CPU time, but it bounds what overlap can buy.

### 2.7 Indirect draws and dispatches, mesh dispatches
- **[V]** `ExecuteIndirect` with `MaxCommandCount = max` is **expanded into `max` separate `Cmd`s**, each with its own full state clone (`glue.rs:2051-2059` mesh, `:2072-2103` dispatch, `:2122-2137` draw). That holds even when a count buffer says fewer, or 0, will run. Each one is then prepped separately, which repeats `remirror_tables` over the same tables. [I] So many of the 8,200 dispatches and 4,300 draws are probably records of a few `ExecuteIndirect` calls. [D] 840 of the 869 G-buffer draws in a traced window were one-record indirect mesh draws.
- **[V]** Each indirect record gets an **`encode_gate`**:
  - a **new `MTLBuffer` allocation** (`newBufferWithLength`) for each record (`gfx.rs:3018-3026`);
  - two `useResource` calls;
  - **two `memoryBarrierWithScope(Buffers)`** around a 1×1×1 compute dispatch (`gfx.rs:3009-3058`).

  This applies to dispatches (`:3106-3113`) and to draws and mesh draws, in a separate compute encoder per render pass (`:3318-3353`).
- **[V]** Mesh dispatches, direct (`glue.rs:1971-1990`) or indirect, are encoded as `drawMeshThreadgroups…` (`gfx.rs:3587-3597`, `:3639-3647`).

### 2.8 Fences, waits, cross-queue dependencies
- **[V]** Memory-value waits (`Wait32/64BitValueX`) and fence waits are resolved **on the CPU** (`hold.rs:139-205`, `title.rs:467-476`: "Queue waits remain on the CPU until completion, including committed producers"). The value is read with `read_title` → `PoolTable::resolve` plus `safe_read` (`title.rs:663-671`).
- [I] A consumer queue therefore waits for:
  1. the producer's command buffer to finish on the GPU;
  2. a CPU poll: the next pump, from a title call or the 1 ms timer, **after it gets `TITLE`**;
  3. its own encoding.

  That is a GPU→CPU→GPU round trip per cross-queue dependency. [D] There are about 100 value writes and waits a world frame (`VICTORY_TRACE_WRITES`); the title's four compute queues each start their lists with a wait on a value a graphics list writes (`hold.rs:4-8`).
- **[V]** A bottom-of-pipe value write is a host-recorded fill (`NativeList::write_value`, `list.rs:1564-1568`). The host therefore knows, at record time, which submission will write which address and value.

### 2.9 Presents
**[V]** A present costs one small render pass into the drawable and never blocks (`present.rs:326-`). It does not pace anything.

---

## 3. Memory model

- **[V/D] Pools.** `XMemAllocatePhysicalPages` makes one Mach memory entry per pool. Title mappings are `mach_vm_map` aliases of it. The observer feeds `PoolTable` (`glue.rs:30-42`, `memory.rs:98-`; `native-host.md:64-80`).
- **[V] One no-copy `MTLBuffer` per pool,** over the pool's own base mapping, made at first use (`host.rs:659-`, `metal.rs:513-531`, `newBufferWithBytesNoCopy`, `StorageModeShared`). **Zero-copy for buffers:** heap buffer views, root views, vertex and index buffers, indirect records and fills all point into pool buffers, at `gpuAddress + (pool pointer − base)` (`metal.rs:583-585`).
- **[V] When a range is not linear in one pool,** `title_alias` wraps the title's own virtual pages in a no-copy buffer (16 KiB aligned). The buffer is cached by mapping signature: up to 1,024 small and 64 large (`host.rs:486-577`).
- **[V] How shaders reach title memory.** Shaders are translated with `zero_copy_memory: true` (`native/shaders.rs:27`), and reach it in three ways:
  - **Page table** (`t0` of the memory space): two levels, 64 KiB pages. Each entry names a heap index of a view pair `(pool, 2 GiB chunk)` and an offset (`addr.rs:133-170`). Up to 255 pairs per heap, kept in reserved heap entries (`addr.rs:33-50`, `host.rs:1937-1961`).
  - **Root views:** a pair view and an offset in it for compute (`host.rs:1813-1830`). Vertex and pixel programs look up every access in the page table ([D] `VICTORY_TRACE_ROOT_SPAN` paragraph).
  - **Per-heap side tables:** the view-stride table (`t255`, one dword per heap index, about 8 MiB) and the view addresses (`t1`, 16 bytes per entry). Both are kept current by every `mirror` (`host.rs:1360-1369`, `:1884-1900`, `:2047-2061`).
- **[V] What is copied, and why:**
  - **Textures, every one.** GFX10 swizzled layouts are not Apple's, so each title texture gets a host `MTLTexture` (`StorageModeShared`). It is detiled on the CPU and uploaded with `replaceRegion` (`textures.rs:456-531`, `gfx.rs:1330-1364`, `:1446-1479`).
  - Render targets, depth and textures the GPU writes become the host's: they are never filled from title memory again (`textures.rs:1570-`).
  - UAV textures are retiled back into title memory after completion (copy-back, §2.3).
  - Depth-stencil textures are never watched or uploaded.
  - Typed buffer views are `texture_buffer` views over the pool buffer, not copies.
  - Several mitigations exist for duplicated copies: identical-copy sharing, placement coverage and a budget (`native-host.md` #294, #356).
- **[I]** On a 256 GB machine the texture budget and residency choices stop mattering. What dominates is the CPU cost of keeping copies coherent.

---

## 4. Change detection: every place the host discovers title writes

| What changes | Mechanism today | Where |
|---|---|---|
| Descriptor records written by device calls | Explicit: `record()` → `mirror()` | `descriptor.rs:535-568`, `:720-737` |
| Descriptor records written with plain stores (about 40k a frame) | **Comparison at each command:** `safe_read` of the bound span (≥16 entries), 12-byte compare with `mirrored`/`pending_mirror` | `host.rs:1659-1704` |
| Same, diagnostic only | **Write trap:** `VICTORY_TRACE_DESCRIPTORS=sites` makes heap pages read-only at each submission; the signal handler records the site and reopens the page; a lock-free table | `glue.rs:230-234`, `native/descriptor_trace.rs`, `victory_platform::watch`; doc `native-host.md:186` |
| Heap buffer views over remapped pages | Pool-table **generation counter**, then a per-range mapping **signature hash** | `host.rs:606-656`, `memory.rs:187-211` |
| Page tables | **Generation counter**; full rebuild on change | `host.rs:1904-1924` |
| Textures, sampled | First upload at the first submission; **background scanner** (`blake3` of whole memory, round after round); **hot probes** (8 pages + one sample per mip, 600 submissions after a change); **blank probes** (256 bytes); periodic whole re-reads (`WHOLE_EVERY`, backoff); hash compared with the last upload | `textures.rs:738-797`, `:881-1200`, `:1994-2236` |
| Textures the GPU wrote | Assumed never rewritten by the CPU (marked guess) | `textures.rs:1562-1569` |
| Memory-value waits | CPU polling of the word (`safe_read`) at each pump and every 1 ms | `title.rs:497`, `:663-671`, `glue.rs:105-116` |
| Title memory freed | `VICTORY_TRACE_FREED` only (diagnostic) | `native/freed.rs` |

**Writes the host performs itself, and whether it uses them:**
- **DirectStorage** decodes into pool pages through `write_physical` or `PageWindow`. Both call `report_written(pages)` (`crates/victory-hle/src/modules/xmem_physical.rs:810-830`, `:849-850`). **On macOS `report_written` does nothing** (`xmem_physical.rs:330-339`: `#[cfg(not(windows))] let _ = page; // the GPU reads title memory itself`). On Windows it calls `victory_gpu::kernel_will_write`. [V] **So the hook that would tell the GPU host "these pages were just written by a file read" exists, and is thrown away on macOS.** The texture sync instead rediscovers streamed textures through probes, the scanner and whole re-reads.
- **Copy-back** writes title memory and records the new hash as `last` (`textures.rs:1305-1307`), so that write is known.
- **GPU fills, copies and UAV writes:** known per submission (`note_written`, `take_gpu_written`, `host.rs:1556-1582`).

---

## 5. Existing measurement

Every switch below is off by default. "fl" means printed with the frame log line (every 64 frames).

| Variable | Read at | What it gives |
|---|---|---|
| (always) "native draws so far" | `glue.rs:1432-1447` (from `queue.rs:691`) | fl: recorded, encoded, `no_pipeline`, mesh, indirect, copies, `use_resource`, `heap_resources`, `heap_entries`, `heap_allocations`, `heap_set_mb`, `metal_mb`, `footprint_mb`, dropped counts, `typed_views`, `resource_heaps` |
| (always) "frame presented" | `queue.rs:698-719` | at power-of-two frames: draws and dispatches since the last line |
| (always) "textures copied back so far" | `glue.rs:1467-1470` | fl: count, checks, KiB, µs |
| (always) "native typed buffer views" | `glue.rs:1460-1464` | fl |
| `VICTORY_PROFILE=<s>` | `victory-loader/src/native/bridge.rs:338-342` | count, total and longest `rdtsc` time of every title→host call, top 40. **The only existing CPU timer across all calls; includes lock waits** |
| `VICTORY_TRACE_TEXTURE_SYNC=1` | `textures.rs:2015`, `:2232`, `SyncCost::log` `:2382-` | once a second: textures and MiB read, unchanged, blank, unreadable; **time under lock** (hot probes, blank probes, upload); time off the lock; reading threads' read, hash and detile time; budget line |
| `VICTORY_TRACE_DESCRIPTORS=1` / `=sites` | `native/descriptor_trace.rs`, `host.rs:1702` | fl: records checked and changed per frame and heap, most in one submission; `sites`: store sites by write trap |
| `VICTORY_TRACE_RESIDENCY=1` | `victory-metal/src/metal.rs:92-128` | count, total and longest of `add_commit`, `remove_commit`, `made`, `request`, `pool_commit`, `cb_commit`; any call over 50 ms |
| `VICTORY_TRACE_GPU_FAILS=1` | `metal.rs:299-302`, `gfx.rs:1572-1591`, `:1766-1777` | labels; slow command buffers (>1 s) with GPU and **kernel** time; in-flight reports |
| `VICTORY_TRACE_COMMITS=1` | `gfx.rs:2495-2530` | each commit and completion with GPU time |
| `VICTORY_TRACE_HEAP_SET=<frames>` | `host.rs:3285-3288`, `glue.rs:1448-1453` | idle and never-used allocations in heap sets |
| `VICTORY_TRACE_WRITES=1` | `glue.rs:176`, `:2617` | every value write, value wait and submit (about 100 lines a frame) |
| `VICTORY_COUNT_GREEN=1` | `present.rs:130-162` | **present pacing**: presents a second, longest gap |
| `VICTORY_TRACE_SHADER_CACHE` | `glue.rs:1455` | fl: cache counts |
| `VICTORY_PASSES_PER_BUFFER`, `VICTORY_METAL_RESIDENCY_SETS`, `VICTORY_METAL_REQUEST_RESIDENCY`, `VICTORY_TYPED_VIEW_CACHE`, `VICTORY_METAL_TEXTURE_BUDGET_MB`, `VICTORY_TEXTURE_BACK`, `VICTORY_TEXTURE_DROP_TOP_MIP` | `metal.rs:266-307`, `gfx.rs:569`, `glue.rs:75`, `title.rs:297` | behaviour switches that change cost |
| `VICTORY_GPU_TIMING` | `crates/victory-gpu/src/host.rs:889` | **D3D12/Windows host only**, not the native path |

`tools/macos/run-summary.sh` turns the frame lines into fps per 64-frame block (`run-summary.sh:35-172`).

**Missing** (the PR 437 numbers came from outside this tree):
- no measure of time the `TITLE` lock is held, or waited for;
- no per-phase timer in `execute` (prep, remirror, encode, commit);
- no count of re-mirrors per command;
- no count of page-table rebuilds;
- no count of indirect records expanded, or of gate buffers.

---

## 6. Pacing

- **[V]** The host does not pace frames. Present is non-blocking with vsync off (`present.rs:215-227`, `:326-346`). A present waits in the queue's FIFO behind held work.
- **[V]** The title paces itself on its fences:
  - `SetEventOnCompletion` → `fence_poll` (`fence.rs:119-137`);
  - `fence_wait` spins at 200 µs and takes `TITLE` each turn (`glue.rs:281-295`);
  - events are raised by the 1 ms timer (`glue.rs:152-154`).

  [I] Fence latency is therefore at least the GPU's completion, plus up to 1 ms of timer, plus the time to get `TITLE`. While another thread encodes for tens of milliseconds under `TITLE`, a fence the title waits for cannot be observed.
- **[V]** The only CPU waits on the GPU are fence waits, cross-queue value and fence waits resolved on the CPU (§2.8), and `copy_back` (after completion). `submit_passes` never waits (`host.rs:2735-2736`).
- **[I]** The GPU sits idle between a producer's completion and the CPU's re-submission of its consumer. With strict per-queue ordering (order event and encoder fences), the GPU timeline is roughly the sum of every pass, plus every CPU round trip.

---

## 7. Ranked cost centres (CPU side, 565 ms M4 Pro frame)

Order is by my estimate of share. All shares are [I] unless they cite PR 437.

1. **Descriptor re-mirroring: scanning and mirror cost (≈ 250 ms, PR 437).**
   - Scan: `remirror_tables` runs per command, per table, with one syscall per table (`host.rs:1659-1704`, `:1594-1602`), repeated for the same span on every command that binds it.
   - Mirror: `mirror()` does a `VIEWS` mutex lookup, decode, `PoolTable` resolve, **`newTextureView` per texture entry** (`host.rs:1491`), sampler linear search, `heap_entry` map updates, **a residency-set `removeAllocation`+`commit` when an allocation's last entry goes** (`gfx.rs:653-656`; per texture re-mirror [I]), and one more syscall for `record_at` (`host.rs:1517`).
   - Confidence: high on the share, medium on the internal split.
   - Hard to remove because the title writes records with plain stores, so the host has to detect changes somehow (trap or scan). A "mirror" is not a copy, because Metal entries hold `gpuResourceID`s and residency references, not the title's 12-byte handle.
2. **Encoding: Objective-C traffic per command, under Rosetta (est. 60–120 ms).**
   - About 20–30 messages per draw with no state deduplication (`gfx.rs:3439-3725`), `useResource` per pool buffer per command, `setBytes` of argument buffers.
   - The surrounding Rust: `Prep`/`Draw` vectors, `RootArgs` clones (`host.rs:2939`, `:3142-3143`).
   - Confidence: medium.
   - Hard because the x86-64 process runs the Metal driver under Rosetta too, and the strict ordering forces one encoder per pass.
3. **ExecuteIndirect expanded per record, with a gate per record (est. 30–100 ms CPU, plus GPU bubbles).**
   - `max` `Cmd`s per call (`glue.rs:2051`, `:2072`, `:2122`), each one prepped, re-mirrored, `note_written`, with its own state clone.
   - Each gets a new `MTLBuffer` and two barriers (`gfx.rs:3018-3056`).
   - Confidence: medium. The expansion and the per-record gate are certain; the frame share depends on the max/count ratio, which I could not determine.
   - Hard because count buffers are read on the GPU; the host does not know how many records run.
4. **Texture coherence under the lock (est. 60–120 ms).**
   - Two probe rounds of 2 ms and ≥32 probes per submission × about 30 (`textures.rs:2010-2014`, `:881-883`); `replaceRegion` uploads (`:2189`); housekeeping per submission (`:1996-2003`); copy-back on every timer tick and fence poll (`title.rs:381-402`).
   - Plus the submitter blocked on whole reads with `ORDER` held, so the next submission waits.
   - Confidence: high that it is large ([D] measured 28+81+94 ms per second).
   - Hard because textures must be copies, and the host learns about writes only by reading memory.
5. **Lock convoy: one `TITLE` lock for every title thread and host activity (multiplier; est. tens to hundreds of ms of title-thread waiting).**
   - Every list call, every descriptor copy (one lock per descriptor), the 1 ms timer, 200 µs fence spins, and encoding all share it (`glue.rs:28-170`, `:281-295`, `descriptor.rs:732-735`).
   - `ORDER` serialises all submissions (`glue.rs:181`).
   - Confidence: high that it serialises; the size is unknown. [D] `VICTORY_PROFILE` saw about 150 ms methods that were lock waits.
   - Hard because `Rc`/`RefCell` throughout `Title`, `NativeHost`, `NativeList`, and the backend objects are `!Send`. The design depends on one lock (`glue.rs:5-9`, `title.rs:115-118`).
6. **Cross-queue waits resolved on the CPU (pacing more than CPU; est. a large share of wall time).**
   - `hold.rs:139-205`, `title.rs:467-476`.
   - Each of about 100 value waits a frame can cost a GPU drain plus a poll plus lock acquisition.
   - Confidence: medium on the structure, low on the size.
   - Hard because the safety and recovery logic (failed and lost command buffers paying their writes, `Owed`) assumes waits stay on the CPU (#2, #80).
7. **Page-table and mapping maintenance on pool-generation changes (unknown, possibly large under streaming).**
   - Full `addr::build` over all pages, with a linear pair search per page and a new buffer per heap (`addr.rs:133-170`, `host.rs:1904-1924`).
   - Also `follow_title_pages` (`host.rs:606-656`), `upgrade_trimmed_textures` (`textures.rs:2060-2114`), and `PoolTable` mutex contention with DirectStorage and title mapping threads.
   - Confidence: low; the generation-change rate is unknown.
   - Hard because there is no incremental API; every consumer keys on one global generation.
8. **Allocation and cloning on record and submit (est. 10–40 ms).**
   - A full state clone per `Cmd` (`list.rs:2015-2033`).
   - **Two whole-list snapshots per submission** (`glue.rs:201`, `:223`, `title.rs:119-125`).
   - `Vec` and `Rc` churn per prep (`host.rs:2547-2560`, `:1797`).
   - Confidence: medium.
   - Hard because snapshots exist so a title may reset and re-record a list it submitted.
9. **Typed-view promotion after every re-mirror (est. 5–15 ms).**
   - `host.rs:1710-1776`; [D] about 7 ms a frame with the cache.
   - Confidence: medium.
10. **Syscalls for "safe" reads of title memory (folded into 1, 4 and 6; tens of thousands a frame).**
    - `mach_vm_read_overwrite` per table span (remirror, `note_written`), per mirror (`record_at`), per value-wait poll, and per probe (`native/mod.rs:58-83`).
    - Confidence: high that they are numerous; each costs about 1–3 µs under Rosetta (not measured here).
    - Hard because they tolerate unmapped memory without faulting. Descriptor heaps, though, are always mapped while they live.

Also notable: GPU time 146 ms and kernel time 310 ms. [I] Strict ordering (an order event per command buffer and a fence chain between all encoders, `gfx.rs:1595-1611`) and the per-record gate barriers mean the GPU cannot overlap passes. **What "kernel time of the command buffers" (`kernelEndTime − kernelStartTime`, `gfx.rs:1775`) includes, I could not determine from code.** It may include time blocked on `encodeWaitForEvent`.

---

## 8. Cheapest structural changes, and what each needs

1. **Make a mirror a lookup, not a rebuild.**
   - Cache by interned view `(index, generation)`: the decoded entry words, the retained `MTLResource`, the typed view, the stride and address words. Re-mirroring an entry with a known record is then a 24-byte copy plus a refcount (`descriptor.rs:633-642` gives the key; `host.rs:1350-1524` is the target).
   - Cache texture views by `(texture, ViewDesc)`, as `target_views` already does (`textures.rs:1547`).
   - Defer residency remove-commits to once per command buffer: set `dirty` instead of committing at `gfx.rs:655`.
   - Needs: invalidation when a resource is released or a texture re-realized (there is already `resources_epoch`, `pending_mirror`).
   - Expected: most of the 251 ms.
2. **Scan once per submission, and only dirty pages.**
   - Deduplicate `(heap, span)` per `execute`; `resources_named` already does this with a `HashSet`, `host.rs:1615-1627`.
   - Read heap records with plain loads: heaps are the title's committed descriptor memory, so check the mapping once per heap, not per read.
   - Then make the existing write trap (`VICTORY_TRACE_DESCRIPTORS=sites`, `victory_platform::watch`) the production mechanism: protect heap pages at submit, and let the fault handler set a dirty bit per page. Re-mirror only dirty pages.
   - Needs: the trap's limit (one fault per page per interval) is fine for dirty bits; check the kernel `EFAULT` case for `read()` into heap pages.
3. **One command per `ExecuteIndirect`, one gate for all its records.**
   - Prep and encode `Cmd::Indirect { records, max, count }` once.
   - Gate with one dispatch of `max` threads into a sub-allocated ring buffer of gated arguments (no `newBuffer` per record), and one barrier pair per call.
   - Then encode `max` indirect draws or dispatches from that buffer, or better, an `MTLIndirectCommandBuffer` built on the GPU.
   - Needs: `glue.rs:2022-2145`, `list.rs` Cmd, `gfx.rs:3009-3058`, `:3314-3353`.
4. **Take encoding off the title threads and split the lock.**
   - A dedicated submission thread (or one per title queue) owns `NativeHost` and the backend. Title threads hand over immutable recorded lists, with `Arc` instead of `Rc`, or plain data instead of `Rc`s in `Cmd`.
   - Recording then needs only the list's own lock.
   - Texture probes and uploads, copy-back and page-table rebuilds can go to workers, or to the submission thread ahead of time.
   - Needs: replacing `Rc`/`RefCell` in `NativeList`, `Cmd`, `NativeHeap` and `Title`. This is the largest change, but it is what lets 36 cores matter. Metal objects are thread-safe; only the host's own structures are not.
5. **Cross-queue waits on the GPU.**
   - The host records every bottom-of-pipe value write itself (`list.rs:1564-1568`). Map `(address, value)` to an `MTLSharedEvent` value, signalled by the producer's command buffer.
   - Let the consumer `encodeWaitForEvent` instead of being held on the CPU. Keep the CPU path only for waits on words no host-known writer produces.
   - Needs: `hold.rs`, `title.rs:467-568`, `Owed` (a failed producer still pays its event, as now).
   - Removes the GPU drain + 1 ms poll + lock per dependency.
6. **Use the DirectStorage write hook.**
   - On macOS, make `report_written` (`xmem_physical.rs:330-339`) feed a dirty-page journal to the GPU host. Streamed textures become known dirty without probes, scanner rounds or blank probes.
   - Pair with **GPU detiling**: a compute kernel reads the zero-copy pool buffer and writes the `MTLTexture`, as `metal-backend.md` §2 already proposes. Uploads and detiles then leave the CPU and the lock.
   - Needs: a page→texture index (`at_pool`, `placed_pools` exist), the swizzle math ported to a shader.
7. **Incremental page tables.**
   - Apply map and unmap events from `PoolObserver` (`glue.rs:40`) to the existing table words instead of rebuilding.
   - Make `Pairs::pair` a `HashMap`.
   - Give one generation counter to each consumer, not one global.
   - Needs: `addr.rs`, `host.rs:1904-1924`; double-buffering for in-flight readers (`Pages` are already kept alive by submissions).
8. **Cheap encoder hygiene.**
   - Skip redundant per-draw state.
   - Allocate gate and argument data from a per-frame ring.
   - Stop the per-batch thread spawns in `prepare` (`textures.rs:2370-2376`; use a pool).
   - Stop the second list snapshot when the budget is off (`glue.rs:201`).
9. **Leave Rosetta for the host.** [I] This is structural, not cheap. The arm64 recompilation (ROADMAP §4) or an out-of-process arm64 GPU host would remove translation overhead from every Rust and Metal driver instruction on this path.

---

## 9. What I could not determine

- What PR 437 timed as "host lock held", and whether title recording calls are inside its 471 ms. Its instrumentation is not in this tree.
- How often `PoolTable::generation` changes per world frame, so the page-table rebuild and `follow_title_pages` share.
- The split of the 93,000 mirrors into texture, buffer and sampler entries, so how many `newTextureView` calls and residency commits a frame makes.
- The max-to-actual ratio of `ExecuteIndirect` records, so how many of the 8,200 + 4,300 commands are expanded records and gates.
- How many title threads record lists at the same time, and how long they wait on `TITLE`. `VICTORY_PROFILE` could show it.
- What Metal's command-buffer "kernel time" covers.
- The real per-call cost of `mach_vm_read_overwrite` and Objective-C messages under Rosetta on an M5 Ultra.
