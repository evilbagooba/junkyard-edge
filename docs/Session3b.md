# First Frame: A Hand-Built WebSocket Frame, and a Bug in the Runtime

_Part of the Autonomous Edge Micro-Datacenter project_

## The Goal

Session 3 proved the phone can complete a WebSocket **handshake** outbound. A handshake carries no data. This session's goal was the first real payload:

> After the handshake, send **one binary frame** carrying the project's 20-byte `Agent` struct, built byte by byte by hand — no WebSocket library — and have the gateway receive it as a 20-byte message with the right values inside.

The frame was built in a new binary, `ws-agent`, developed alongside the Session 3 handshake client. The gateway is the same Python `websockets` server on the lab computer, upgraded this session to decode and print every message it receives. Because the lab computer is on Tailscale, the client targets its tailnet address — so the phone run works from anywhere, not just the lab LAN. The laptop run was done from a cafe to prove exactly that.

## The Frame, Byte by Byte

A WebSocket frame (RFC 6455 §5.2) for this payload is 26 bytes:

```
[0]    0x82        FIN set + opcode 0x2 (binary) — one frame, one complete message
[1]    0x80 | 20   MASK set + payload length (20 < 126, so the length fits in 7 bits)
[2..6] key         4-byte masking key — fixed at [0x12, 0x34, 0x56, 0x78] for this test
[6..26] payload    the 20 Agent bytes, each XORed with key[i % 4]
```

Three design choices worth recording:

- **The payload is the server's own struct.** `bytemuck::bytes_of(&agent)` over the same `#[repr(C)]` `Agent` used by `main.rs` — `id: u32` at offset 0, then `x, y, vx, vy: f32` at 4/8/12/16. Five 4-byte fields, all 4-byte aligned, so no padding: exactly 20 bytes. Only the data half of the server code transfers to a client; the listener machinery (warp, the `watch` channel, `Message::binary`) has no client counterpart — this hand-built frame is the manual replacement for that one `Message::binary` line.
- **Byte 1 is derived, not hardcoded:** `0x80 | payload.len() as u8`, so the header follows the payload if the struct ever changes size (valid while the payload stays in the sub-126 length tier).
- **Test values are unique per field** — `id=1, x=20.0, y=30.0, vx=1.0, vy=1.0` — so any offset, masking, or field-order error shows up as a wrong number in a specific field, instead of hiding behind symmetric values.

Client→server frames **must** be masked; the server closes the connection on an unmasked one. The key is not encryption — it travels in plaintext inside the frame. It exists so a client cannot put attacker-chosen raw byte patterns on the wire past intermediary proxies (RFC 6455 §5.3). A production client generates a fresh unpredictable key per frame; a fixed key here makes the XOR arithmetic checkable by hand while debugging.

The buffer is built once in a `Vec::with_capacity(26)` — the exact frame size — so construction does no reallocation. Wire order has one sacred sequence: write handshake → read the `101` → write frame.

## The Result

Gateway side, on receipt:

```
message: 20 bytes
  decoded -> id=1 x=20.0 y=30.0 vx=1.0 vy=1.0
```

The gateway decodes with `struct.unpack("<Iffff", ...)` — little-endian `u32` + four `f32`s, the same layout as the struct and the JS client's `DataView` offsets. Every field landed in the right slot: header, mask bit, key placement, and XOR indexing all correct. The same result was then reproduced **from the phone** over Tailscale.

Two observability lessons came free on the way:

- The original gateway only printed every **60** messages (it was written to verify a stream). A single successful frame therefore looked exactly like failure: connect, silence, disconnect. *If the running program's output contains strings that aren't in the code you think you saved, believe the output* — in this case the handler edit hadn't been saved at all, and the old counter was still running.
- Length alone would not have proved masking. The decode step is the milestone, not the byte count.

Known untidiness: the client exits by dropping the TCP connection without a WebSocket **close frame**, so the gateway logs `ConnectionClosedError: no close frame received or sent`. Expected, and filed as polish for the streaming version.

## The Detour: A Sleep That Never Wakes

With the frame proven, the phone program then refused to exit. After sending, it waits one second (originally `tokio::time::sleep`) before ending — and on the phone it waited forever. The gateway eventually timed the connection out; the process itself had to be killed by hand.

Isolation, in the order it was done:

1. `std::thread::sleep` substituted for the async sleep — **hangs identically.** Both lower to a WASI clock wait (`poll_oneoff` with a clock subscription and no fd subscriptions).
2. The same `.wasm` on the laptop **exits normally** (~1s). Same binary, same runtime version both sides: WasmEdge **0.17.1**.
3. A six-line minimal reproducer — print, `sleep(1s)`, print; no tokio, no sockets, no project code — **hangs on the phone, passes on the desktop.**
4. While hung, `top` shows the process in state **S at 0.0% CPU** with total CPU time `00:00:00` — blocked in a wait, not spinning.
5. Signal behaviour: **SIGTERM does not kill the hung process** (the runtime's graceful-termination check evidently never runs, because the host call never returns); Ctrl-C (SIGINT) works; `timeout -s KILL 10` works, exit code 137.

![The 1-second sleep still running at the 10-second SIGKILL timeout](images/session3b-timeout-kill.jpg)

![The hung process: state S, 0.0% CPU](images/session3b-top-blocked.jpg)

Conclusion: the fault is in the Android build's handling of a clock-only `poll_oneoff` — below the async runtime, below the standard library, below anything in this project.

## Filed Upstream, Verified Fixed

The finding was filed on the WasmEdge issue tracker with the minimal reproducer, version parity (0.17.1 both hosts), the sha256 of the identical binary, and the signal/CPU evidence. A maintainer replied the same evening asking for a retest on a newer release.

The phone's Termux package was upgraded to WasmEdge **0.18.1**, and the reproducer now runs clean on the same device:

```
$ timeout -s KILL 10 wasmedge sleep-repro.wasm; echo "exit=$?"
start
end
exit=0
```

Fix verified, and reported back on the issue. The workaround considered mid-session (removing the sleep entirely) was reverted — `ws-agent` uses `tokio::time::sleep` again, since a blocking sleep would stall the single-threaded reactor once the streaming loop lands.

## Status After This Session

- Outbound WebSocket from the phone is validated **end to end**: handshake *and* data, over LAN and over Tailscale.
- The phone now runs WasmEdge 0.18.1; the laptop remains on 0.17.1 for now (desktop behaviour was never affected).
- Next: the streaming loop — position update per tick, fresh frame every ~16ms — plus the gateway relay that re-serves phone frames to the browser client, so the canvas visualisation can watch the phone's stream live. The gateway's 20s ping / 40s timeout also means a long-lived client needs a pong strategy; for the project's own gateway, disabling its ping is the pragmatic first step.
