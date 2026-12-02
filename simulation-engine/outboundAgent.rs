use bytemuck::{Pod, Zeroable, bytes_of};
use std::error::Error;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

#[repr(C)]
//tells rust to use the same rules as a C comiler
//fields stay in exact order you coded them
//standard padding
//predictable enum tags
#[derive(Clone, Copy, Pod, Zeroable)]
struct agent {
    // matches shape in main as that is what the client expects
    id: u32,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    println!("Outbound Handshake test started");
    let handshake = b"GET / HTTP/1.1\r\nHost: 100.105.81.49:9001\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n";
    let mut stream = TcpStream::connect("100.105.81.49:9001").await?;
    println!("TCP opened");

    let initial_state = agent {
        id: 1,
        x: 20.0,
        y: 30.0,
        vx: 1.0,
        vy: 1.0,
    };

    // write the HTTP upgrade for websockets
    stream.write_all(handshake).await?;
    println!("HTTP upgrade sent");
    let mut buf = [0; 4096];
    let n = stream.read(&mut buf[..]).await?;

    let b = String::from_utf8_lossy(&buf[..n]);
    println!("{b}");

    let payload_bytes: &[u8] = bytes_of(&initial_state);
    let p_len = payload_bytes.len();
    println!("Payload length: {p_len}");
    //create new vector to store frame
    //vector vs arraylist(java) vector stores values, arraylist stores pointers.
    //Both reserve memory dynamically, the difference is what is in those addresses.
    let mut frame: Vec<u8> = Vec::with_capacity(26);
    //since we know the size of the frame, set the memory reservation in advance, in the case it
    //needs more it just grows. Otherwise we reserve just the right amount

    //130 in dec, 10000010 in bin
    let byte0 = 0x82;
    //mask set true (1000 0000) bitwise OR len set 20 (0001 0100)
    let byte1 = 0x80 | payload_bytes.len() as u8;
    let key: [u8; 4] = [0x12, 0x34, 0x56, 0x78];

    frame.push(byte0);
    frame.push(byte1);
    frame.extend_from_slice(&key);

    for (i, &byte) in payload_bytes.iter().enumerate() {
        frame.push(byte ^ key[i % 4]);
    }
    println!("payload encoded,frame constructed");
    stream.write_all(&frame).await?;
    println!("frame sent");
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;

    Ok(())
}
