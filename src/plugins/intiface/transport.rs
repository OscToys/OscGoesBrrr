//! Only connection setup is asynchronous. Once connected, the session owns
//! the socket exclusively and can send its final stop commands on shutdown.
use anyhow::{Context, Result, bail};
use smol::{Async, Timer, future};
use std::{
    io,
    net::{Shutdown, TcpStream},
    time::{Duration, Instant},
};
use tungstenite::{WebSocket, stream::MaybeTlsStream};

pub(super) type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

async fn dial(uri: &str) -> Result<TcpStream> {
    let url = url::Url::parse(uri)?;
    let host = url
        .host_str()
        .context("Missing host")?
        .trim_matches(['[', ']']);
    let port = url.port_or_known_default().context("Missing port")?;
    let mut failure = io::Error::new(io::ErrorKind::AddrNotAvailable, "No addresses found");
    for address in smol::net::resolve((host, port)).await? {
        let timeout = async {
            Timer::after(Duration::from_secs(2)).await;
            Err(io::ErrorKind::TimedOut.into())
        };
        match future::or(Async::<TcpStream>::connect(address), timeout).await {
            Ok(socket) => {
                let tcp = socket.into_inner()?;
                tcp.set_nonblocking(false)?;
                tcp.set_nodelay(true)?;
                tcp.set_write_timeout(Some(Duration::from_secs(1)))?;
                tcp.set_read_timeout(Some(Duration::from_secs(3)))?;
                return Ok(tcp);
            }
            Err(error) => failure = error,
        }
    }
    Err(failure.into())
}

fn upgrade(uri: &str, tcp: TcpStream) -> Result<Socket> {
    let (socket, _) = tungstenite::client_tls(uri, tcp)?;
    // Set the short session timeout on the actual I/O handle. Windows
    // can keep a different timeout on the cloned shutdown handle.
    let tcp = match socket.get_ref() {
        MaybeTlsStream::Plain(tcp) => tcp,
        MaybeTlsStream::NativeTls(tls) => tls.get_ref(),
        _ => bail!("Unsupported socket"),
    };
    tcp.set_read_timeout(Some(Duration::from_millis(8)))?;
    Ok(socket)
}

pub(super) fn connect(uri: &str, cancelled: impl Fn() -> bool) -> Result<Option<Socket>> {
    let deadline = Instant::now() + Duration::from_secs(3);
    let interrupt = async {
        while !cancelled() {
            if Instant::now() >= deadline {
                bail!("Connection timed out");
            }
            Timer::after(Duration::from_millis(25)).await;
        }
        Ok(None)
    };
    let mut negotiating = None;
    let attempt = async {
        let tcp = dial(uri).await?;
        // Native TLS and the WebSocket upgrade use blocking I/O. Retain a
        // shutdown handle, and give the blocking task no access to app state.
        negotiating = Some(tcp.try_clone()?);
        let url = uri.to_owned();
        let socket = smol::unblock(move || upgrade(&url, tcp)).await?;
        negotiating = None;
        Ok(Some(socket))
    };
    // Dropping the losing future discards a pending DNS result or closes
    // the in-progress TCP connection. Interrupt any blocking upgrade as well.
    let result = smol::block_on(future::or(interrupt, attempt));
    if let Some(tcp) = negotiating {
        let _ = tcp.shutdown(Shutdown::Both);
    }
    result
}
