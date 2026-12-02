use std::error::Error;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    println!("Outbound Handshake test started");
    let handshake = b"GET / HTTP/1.1\r\nHost: 192.168.0.44:9001\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n";
    let mut stream = TcpStream::connect("192.168.0.44:9001").await?;
    println!("TCP opened!");
    // Write some data.
    stream.write_all(handshake).await?;

    let mut buf = [0; 4096];
    let n = stream.read(&mut buf[..]).await?;

    let b = String::from_utf8_lossy(&buf[..n]);
    println!("{b}");
    Ok(())
}
