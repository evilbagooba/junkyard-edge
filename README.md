# Junkyard Edge

An autonomous, solar-powered edge computing cluster built entirely from decommissioned Android smartphones. Phones run on-device computer vision against their real physical surroundings and stream detected positions/motion to a client UI over a raw-binary WebSocket — no cloud infrastructure involved.

Full rationale, architecture tiers, and technology decisions live in [ARCHITECTURE.md](docs/ARCHITECTURE.md).

## How it works

A Rust core compiles to WebAssembly (`wasm32-wasip1`) and runs under the [WasmEdge](https://wasmedge.org/) runtime on each donor phone via Termux. It streams state over a WebSocket as raw binary (via `bytemuck`/`#[repr(C)]` struct casting) rather than JSON, so a JS/WebGL client can read coordinates straight out of an `ArrayBuffer` with `DataView` at high frame rates without garbage-collector overhead.

Currently, the core generates its coordinates from a synthetic flocking/herding physics simulation rather than real camera input — see Status below for why, and [ARCHITECTURE.md](docs/ARCHITECTURE.md) §1 for how that's expected to change.

```
simulation-engine/   Rust -> Wasm simulation core (WasmEdge / WASI)
client-bridge/       Minimal HTML/JS client that consumes the binary WebSocket stream
```

## Architecture (as built)

```mermaid
flowchart LR
    subgraph Phone["Galaxy A32 5G — Termux, no root"]
        WasmEdge["WasmEdge 0.18.1"] --> Core["Rust core compiled to Wasm<br/>single-agent sim, 16ms tick"]
    end
    Core -- "binary WebSocket<br/>20-byte #[repr(C)] struct, bytemuck" --> Client["HTML/JS client<br/>DataView readout"]
    Core -. "inbound WS fails on Android WasmEdge build<br/>→ producer model: phone pushes outbound (Sessions 3–3b, validated)" -.-> Gateway["Lab PC / Raspberry Pi gateway<br/>(Tier 2, designed)"]
```

For presenting this project, see [TALKING_POINTS.md](TALKING_POINTS.md).

## Architecture tiers

1. **Tier 1 — Autonomous Observer:** a single phone runs the simulation locally and streams to a laptop/simulator.
2. **Tier 2 — Local Mesh:** 3–5 phones on an air-gapped Wi-Fi subnet, gatewayed through a Raspberry Pi.
3. **Tier 3 — Distributed Solar Hive:** a fully off-grid array, wired Ethernet + 12V LiFePO4/solar power, orchestrated with K3s.

See ARCHITECTURE.md §3 for details on each tier and §4 for the full stack decision matrix (Wasm vs. Docker, Rust vs. Go, K3s vs. K8s, WebSockets + raw binary vs. REST+JSON, and the planned React Native/Expo client). **Status key: Tier 1 is partially built; Tiers 2–3, real camera CV, flocking, and the React Native client are designed only, not built.**

## Status

- Rust → Wasm build pipeline working locally (`wasm32-wasip1` target, `wasmedge` runner configured via `.cargo/config.toml`). See [Session1.md](docs/Session1.md) for the dev environment setup (Neovim/rust-analyzer) and the Tokio single-threaded/WASI constraints that had to be worked around.
- First successful on-device execution: WasmEdge running natively under Termux on a Samsung Galaxy A32 5G, no root required.
- Known constraint: the Android build of WasmEdge doesn't currently accept **inbound** WebSocket connections (socket-handling gap in that runtime build). The architecture already treats phones as telemetry *producers* rather than listeners, so this pushes the design toward that model earlier than planned — a laptop or Raspberry Pi (the Tier 2 gateway) does the listening/serving instead. Full debugging log in [Session2.md](docs/Session2.md).
- Outbound validated end to end (Sessions 3–3b): a hand-written Rust client on the phone completes the WebSocket handshake with no WS library, and its first hand-built, masked binary frame — the same 20-byte `Agent` struct — was decoded field-perfect by the gateway, over the lab LAN and over Tailscale. See [Session3.md](docs/Session3.md) and [Session3b.md](docs/Session3b.md).
- Second Android runtime gap found in Session 3b: on WasmEdge 0.17.1, a clock-only `poll_oneoff` wait (any sleep) never wakes on Android, though the identical binary and runtime version work on desktop. Isolated to a six-line reproducer, filed upstream, and verified fixed in 0.18.1; the phone now runs 0.18.1. Details in [Session3b.md](docs/Session3b.md).
- The synthetic flocking/herding simulation currently in `simulation-engine/` is a stand-in used to validate the Rust/Wasm/WasmEdge/WebSocket pipeline first. Real on-device computer vision (replacing the simulation as the source of streamed coordinates) is the target, not yet built — see ARCHITECTURE.md §1 and its open camera-privacy questions in §5 before that lands.

## Development

Requires the Rust toolchain with the `wasm32-wasip1` target and `rustup component add rust-analyzer` for editor support. `simulation-engine/.cargo/config.toml` pins the build target and routes `cargo run` through the `wasmedge` runner.

```
cd simulation-engine
cargo run
```

On an Android donor device, install [Termux](https://f-droid.org/packages/com.termux/) (F-Droid build, not Play Store) and run `termux-setup-storage`, then follow the transfer/setup steps in Session2.md to get WasmEdge and a compiled `.wasm` binary onto the device.

## Motivation

This project explores compute-per-watt engineering for constrained, battery/solar-powered devices — see [ARCHITECTURE.md](docs/ARCHITECTURE.md) §2 for the full context.
