# Outbound Works: A Hand-Written WebSocket Handshake from a Recycled Phone

_Part of the Autonomous Edge Micro-Datacenter project_

## The Goal

Session2 ended with a precisely bounded unknown. The Android build of WasmEdge (0.17.1) hangs on **inbound** WebSocket connections — isolated by a control experiment: identical `.wasm`, identical runtime version, desktop handshakes instantly, phone hangs. The Rust code was exonerated; the gap was in the runtime's Android socket handling for listeners.

That left one question deciding the whole architecture:

> Do **outbound** connections from the same Wasm binary on the phone work?

If yes, the producer model holds: phones compute and push telemetry out to a gateway that does the listening. If no, the runtime itself has to be replaced. This session was built to answer only that.

The client in this session is hand-written Rust — no WebSocket client library. The handshake is a manually constructed HTTP upgrade request over a raw TCP stream, written to learn what the protocol actually is underneath the libraries used in Sessions 1–2. A small Python `websockets` server (installed and run with `uv`) on a lab computer at `192.168.0.44:9001` acted as the gateway: it logs `client connected` only after a successful upgrade, and counts frames from proper clients.

## Step 1: A Second Binary, and a Familiar Failure

The existing server binary was left untouched. A new binary target, `handshake-test`, was registered in `Cargo.toml` alongside it (multiple `[[bin]]` sections are how Cargo builds several executables from one package).

The first run attempt produced a wall of errors — `target/wasm32-wasip1/debug/handshake-test.wasm: 1: ~: not found`, ending in a shell syntax error, with WASI strings (`wasi_snapshot_preview1`, `poll_oneoff`, `fd_write`) visible in the noise. Diagnosis: the shell was executing the `.wasm` file as a shell script. A `.wasm` file is not an executable; it is data for a runtime. Run through `wasmedge` explicitly, the same file worked. The build had succeeded all along — only the launch was wrong.

## Step 2: Why `tokio_wasi`, Revisited Properly

Building this client forced a question Sessions 1–2 had answered only by recipe: why the `tokio_wasi` fork at all?

Stock tokio's networking is built on OS readiness polling (`epoll` on Linux, `kqueue` on macOS) and OS threads. WASI Preview 1 offers neither: a Wasm binary runs sandboxed, with no direct OS access, and the runtime mediates everything through WASI syscalls. `tokio_wasi` keeps tokio's async API (`TcpStream::connect().await`, `read`/`write_all` via the `AsyncReadExt`/`AsyncWriteExt` traits) but implements the reactor over WASI's `poll_oneoff` instead of `epoll`. WasmEdge, outside the sandbox, translates `poll_oneoff` back down to the host OS's real polling.

Same code model, different plumbing — chosen because the host environment requires it, not because it is faster.

And the reason Wasm is worth this friction at all, for this project specifically: native Rust compiles per CPU architecture, so a mixed cluster of donated phones would need a build per architecture. The one `.wasm` file runs on any of them, provided a runtime is present.

## Step 3: TCP Opens, the Protocol Refuses

First client attempt: connect, then send `hello world!`.

```
Outbound Handshake test started
TCP opened!
Error: Os { code: 14, kind: ConnectionRefused, message: "Connection refused" }
```

The output plus the code structure localised the failure exactly: the `println!` after `connect().await?` printed, so the connect succeeded; the only other `?` was on `write_all`, so the refusal came from the write. The gateway is a WebSocket server: its first act on a new connection is to parse an HTTP upgrade request. `hello world!` is not one, so the connection was refused at the protocol layer. Frames cannot be counted before a handshake — the gateway's handler (which prints `client connected`) only runs after a successful upgrade, as the earlier loopback test with a real WebSocket client had shown.

Lesson, stated plainly: **transport opened, protocol refused.** Two different layers, two different results, one output.

## Step 4: Building the Handshake by Hand

The replacement payload was the RFC 6455 opening handshake, as a single byte string:

```
GET / HTTP/1.1\r\n
Host: 192.168.0.44:9001\r\n
Upgrade: websocket\r\n
Connection: Upgrade\r\n
Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n
Sec-WebSocket-Version: 13\r\n
\r\n
```

Two construction bugs were caught in review before this ever reached the phone:

1. **Literal newlines are bytes too.** Writing the string across multiple source lines inserts real `\n` characters on top of the explicit `\r\n`s — and a stray blank line in HTTP means "headers over", which would have truncated the handshake after its first line. The string has to be one logical line in source; `\r\n` does all the work.
2. **The header block must end with an empty line** — a final `\r\n\r\n`, not a single `\r\n` after the last header. Without it, a correct server simply waits for headers that never formally end.

A first version also read from the stream *before* writing the handshake — a deadlock by construction, since the server waits for a handshake before sending anything and the client was waiting for a response before sending one. Silent hang is the signature of both sides parked in `.await`, each waiting for the other.

With the order corrected (write, then read), the desktop control passed. The gateway logged:

```
client connected
Client disconnected (no close frame)
```

The disconnect line is expected behaviour, not an error: the test client exits after reading the response, dropping the TCP connection without sending a WebSocket close frame, and the server reports exactly that. (In an earlier version of the gateway this surfaced as a Python `ConnectionClosedError` traceback; catching it turned a wall of stack trace into one honest log line.)

## Step 5: The Boss Fight — Same Binary, on the Phone

The `.wasm` was transferred to the Galaxy A32 with `scp` into Termux (`sshd` on Termux listens on port 8022; files land directly in Termux's exec-permitted home, avoiding the `adb`/shared-storage pipeline from Session2 entirely) and run unmodified:

```
~ $ wasmedge handshake-test.wasm
Outbound Handshake test started
TCP opened!
HTTP/1.1 101 Switching Protocols
Date: Wed, 02 Dec 2026 05:02:37 GMT
Upgrade: websocket
Connection: Upgrade
Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=
Server: Python/3.11 websockets/17.4
```

The gateway logged repeated clean `client connected` / `Client disconnected` cycles across runs.

One detail worth noticing: `Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=` is the exact value RFC 6455's own worked example produces for the sample nonce `dGhlIHNhbXBsZSBub25jZQ==` used in this handshake. The server independently computed it from the key the hand-written client sent — the handshake was not merely accepted, it was spec-correct.

![Phone running the handshake test in Termux, showing the 101 response](images/session3-phone-101.jpg)
![Gateway log on the lab computer showing repeated successful connections](images/session3-gateway-log.png)

## The Result

| Direction | Desktop WasmEdge | Android WasmEdge (Galaxy A32) |
|---|---|---|
| Inbound (Session2) | Works | Hangs |
| Outbound (Session3) | Works | **Works — `101 Switching Protocols`** |

The Android runtime's socket gap is **inbound-specific**. Outbound connections from a Wasm binary under Termux complete a full WebSocket handshake against a gateway on the LAN.

That validates the producer architecture Session2 pointed at: phone nodes compute and push out; a gateway (lab computer today, the Tier 2 Raspberry Pi in the design) listens and serves. Tier 2 is now a gateway problem, not a runtime dead end.

## Takeaways

- A `.wasm` file failing with shell errors means it was launched as a script, not through its runtime — check how it was started before suspecting the build.
- Print statements placed between fallible operations are a localisation tool: the last print that appears and the first `?` after it bracket the failing call exactly.
- "Connection refused" after a successful connect is a protocol-layer answer, not a transport failure. Keep the layers separate or the debugging goes in circles.
- Readiness (`readable().await`, `poll_oneoff`, `epoll`) is a hint that data *may* be ready, not a guarantee — async runtimes exist partly to absorb that gap for you.
- Hand-writing one handshake teaches more about WebSocket than a library call does: it is an HTTP upgrade, then framed bytes, and the close handshake is a frame, not a disappearance.

## Next

Session 3b: after the handshake, send actual frames — the same 20-byte `bytemuck` Agent payload the server in `simulation-engine/` streams, masked as client frames require — and have the gateway count them for 10 seconds against the 16ms tick (≈600 expected). If the counts match, the phone is streaming real telemetry in the producer model, and the original server architecture can be re-pointed outbound.
