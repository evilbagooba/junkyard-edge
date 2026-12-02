# Talking Points — Junkyard Edge (interview prep)

_One rule for using this project in interviews: describe Tier 1 as built, Tiers 2–3 / CV / flocking / React Native as designed. The honesty is the strength — every claim below maps to code or a session note in this repo._

## 60-second pitch

> "I wanted to know how much useful compute you can get out of phones that would otherwise be e-waste, under a strict power budget. So I built a small edge node: a Rust program compiled to WebAssembly, running under WasmEdge inside Termux on a recycled Galaxy A32 — no root, no cloud. It runs a simulation at 60 ticks a second and streams the state as raw binary over a WebSocket to a web client. The interesting part wasn't the simulation, it was what broke: the Android build of WasmEdge won't accept inbound socket connections. I isolated that with a control experiment — same bytecode, same runtime version, works on desktop, hangs on the phone — so the bug was in the runtime's Android socket layer, not my code. That pushed the design to a producer model, where phones push telemetry out to a gateway, which is actually how real edge systems are usually shaped anyway."

## What's built vs. designed (say this before they ask)

- **Built:** Rust→Wasm (`wasm32-wasip1`) pipeline; WasmEdge running natively on a Galaxy A32 5G under Termux; binary WebSocket streaming (desktop-verified handshake); HTML/JS client reading the stream with `DataView` and displaying the agent readout.
- **Found, not fixed:** inbound WebSocket connections hang on the Android WasmEdge build (Session2). Outbound test is Session 3.
- **Designed only:** multi-agent flocking, real camera CV (with the privacy constraints in ARCHITECTURE.md §5), Tier 2 Pi gateway / mesh, Tier 3 solar + K3s, React Native client.

## The 5 deep-dive questions

**1. Why WebAssembly instead of Docker or a native Android app?**
Docker carries OS-level overhead and per-architecture images. Wasm is one portable bytecode for 32- and 64-bit donor phones, small footprint, fast cold start, and sandboxed — which matters when the hardware is untrusted second-hand devices. The tradeoff is real: WASI P1 is single-threaded and its socket support is exactly where I hit the wall.

**2. Why binary instead of JSON?**
The agent state is a fixed-layout struct: `id: u32` + four `f32`s = 20 bytes. With `#[repr(C)]` + `bytemuck` I cast the struct straight to bytes — no serialisation, no string parsing, no GC pressure at 60fps — and JS reads fixed offsets with `DataView`. JSON would be several times larger and pays parse cost per frame. If the schema needed to evolve, I'd move to FlatBuffers; for a fixed struct, raw casting is simpler and faster. (Code: `simulation-engine/main.rs`, client: `client-bridge/index.html`.)

**3. What was the hardest bug?**
The inbound WebSocket hang (Session2). I worked it in layers: bind address (`127.0.0.1` → `0.0.0.0`, plus a stale log line lying about it), ping to rule out subnet isolation, WSL ruled out by testing from native Windows, `Test-NetConnection` proving TCP connected so the failure was above the socket layer, then a loopback `curl` from a second Termux session removing every network variable — and finally the control: the identical `.wasm` under the identical WasmEdge version on desktop handshakes instantly. Same bytecode, different host → runtime's Android socket implementation.

**4. Why is Tokio single-threaded here?**
WASI Preview 1 has no threads. Tokio's default multi-thread runtime asks the OS for threads and WasmEdge panics (OS error 58). Fix: `#[tokio::main(flavor = "current_thread")]` — cooperative multitasking on one thread, which is fine because the workload is a 16ms tick loop plus an async network loop joined by a `watch::channel`. Cloning the `watch::Receiver` per client gives each connection a subscription handle, not a copy of the simulation.

**5. What would you do next / what did you learn?**
Next is the outbound test (Session 3): phone as producer pushing to a gateway listener — if outbound works, the producer architecture is validated and Tier 2 becomes a gateway problem, not a runtime problem. Lesson: verify platform claims yourself ('prebuilt binary for Android' hid an OS/ABI filename trap and a dynamically-linked binary needing `LD_LIBRARY_PATH`), and when debugging across two machines, run the single-machine control first.

## Numbers to have ready

- 20 bytes per agent frame; 16ms tick ≈ 60fps
- WasmEdge 0.17.1, `android_aarch64` build; Galaxy A32 5G, Termux (F-Droid build), no root
- Target: `wasm32-wasip1`; crates: `tokio_wasi`, `warp_wasi`, `bytemuck`, `futures-util`
- Whole core is 84 lines — I can walk through any line of it.

## If they push on scope

"The simulation is deliberately trivial — it's scaffolding. I validated the toolchain end-to-end first because debugging CV on top of an unproven Rust/Wasm/Android pipeline would have meant not knowing which layer was failing. Sequencing the risk was the engineering decision."
