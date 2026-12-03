use crate::crypto::{sign_nip42_auth, Signer};
use futures_util::{SinkExt, StreamExt};
use socket2::{Domain, Protocol, Socket, Type};
use std::net::{SocketAddr, ToSocketAddrs};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{client_async_with_config, WebSocketStream};

pub type WsStream = WebSocketStream<TcpStream>;

pub struct WsConn {
    pub stream: WsStream,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RecvError {
    Timeout,
    Closed(String),
}

impl std::fmt::Display for RecvError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RecvError::Timeout => write!(f, "timeout"),
            RecvError::Closed(s) => write!(f, "closed: {s}"),
        }
    }
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn parse_ws_host_port(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("ws://")
        .ok_or_else(|| format!("expected ws:// URL, got {url}"))?;
    let (hostport, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h.to_owned(), p.parse::<u16>().map_err(|e| e.to_string())?),
        None => (hostport.to_owned(), 80),
    };
    Ok((host, port, path.to_owned()))
}

pub async fn resolve_target(url: &str) -> Result<(SocketAddr, String), String> {
    let (host, port, _) = parse_ws_host_port(url)?;
    let url_own = url.to_owned();
    let addr = tokio::task::spawn_blocking(move || -> Result<SocketAddr, String> {
        let mut addrs = (host.as_str(), port)
            .to_socket_addrs()
            .map_err(|e| format!("resolve {host}:{port}: {e}"))?;
        addrs.next().ok_or_else(|| format!("no addr for {host}:{port}"))
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok((addr, url_own))
}

impl WsConn {
    pub async fn connect(addr: SocketAddr, url: &str, rcvbuf: Option<usize>) -> Result<Self, String> {
        let stream = if let Some(sz) = rcvbuf {
            let domain = if addr.is_ipv6() { Domain::IPV6 } else { Domain::IPV4 };
            let sock = Socket::new(domain, Type::STREAM, Some(Protocol::TCP))
                .map_err(|e| format!("socket: {e}"))?;
            let _ = sock.set_recv_buffer_size(sz);
            let _ = sock.set_nodelay(true);
            sock.set_nonblocking(true).map_err(|e| format!("nonblock: {e}"))?;
            let _ = sock.connect(&addr.into());
            let std_stream: std::net::TcpStream = sock.into();
            let tcp = TcpStream::from_std(std_stream).map_err(|e| format!("tcp from_std: {e}"))?;
            tokio::time::timeout(Duration::from_secs(10), tcp.writable())
                .await
                .map_err(|_| "connect timeout".to_owned())?
                .map_err(|e| format!("connect writable: {e}"))?;
            tcp
        } else {
            let tcp = tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(addr))
                .await
                .map_err(|_| "connect timeout".to_owned())?
                .map_err(|e| format!("tcp connect: {e}"))?;
            let _ = tcp.set_nodelay(true);
            tcp
        };

        let (ws, _) = tokio::time::timeout(
            Duration::from_secs(10),
            client_async_with_config(url, stream, None),
        )
        .await
        .map_err(|_| "ws handshake timeout".to_owned())?
        .map_err(|e| format!("ws handshake: {e}"))?;
        Ok(Self { stream: ws })
    }

    pub async fn send_text(&mut self, text: &str) -> Result<(), String> {
        self.stream
            .send(Message::Text(text.to_owned()))
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn recv_text(&mut self, wait: Duration) -> Result<String, RecvError> {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
            if rem.is_zero() {
                return Err(RecvError::Timeout);
            }
            match tokio::time::timeout(rem, self.stream.next()).await {
                Err(_) => return Err(RecvError::Timeout),
                Ok(None) => return Err(RecvError::Closed("EOF".into())),
                Ok(Some(Err(e))) => return Err(RecvError::Closed(e.to_string())),
                Ok(Some(Ok(Message::Text(t)))) => return Ok(t),
                Ok(Some(Ok(Message::Ping(p)))) => {
                    let _ = self.stream.send(Message::Pong(p)).await;
                }
                Ok(Some(Ok(Message::Close(c)))) => {
                    return Err(RecvError::Closed(format!("{c:?}")));
                }
                Ok(Some(Ok(_))) => {}
            }
        }
    }
}

/// Raw NIP-42 authentication helper returning `(accepted, challenge_seen)`.
pub async fn authenticate_nip42(
    conn: &mut WsConn,
    signer: &Signer,
    url: &str,
    wait: Duration,
) -> Result<bool, String> {
    let probe = format!(
        "[\"REQ\",\"auth-probe\",{{\"kinds\":[1059],\"#p\":[\"{}\"],\"limit\":1}}]",
        signer.pk_hex
    );
    conn.send_text(&probe).await?;
    let mut challenge: Option<String> = None;
    let mut closed = false;
    loop {
        let left = if closed { Duration::from_millis(400) } else { wait };
        let txt = match conn.recv_text(left).await {
            Ok(t) => t,
            Err(RecvError::Timeout) if closed => break,
            Err(e) => return Err(format!("AUTH probe: {e}")),
        };
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
            if let Some(arr) = v.as_array() {
                match arr.first().and_then(|x| x.as_str()) {
                    Some("AUTH") => {
                        if let Some(ch) = arr.get(1).and_then(|x| x.as_str()) {
                            challenge = Some(ch.to_owned());
                            if closed {
                                break;
                            }
                        }
                    }
                    Some("EOSE") if arr.get(1).and_then(|x| x.as_str()) == Some("auth-probe") => {
                        let _ = conn.send_text("[\"CLOSE\",\"auth-probe\"]").await;
                        break;
                    }
                    Some("CLOSED") if arr.get(1).and_then(|x| x.as_str()) == Some("auth-probe") => {
                        if challenge.is_some() {
                            break;
                        }
                        closed = true;
                    }
                    _ => {}
                }
            }
        }
    }
    let Some(ch) = challenge else {
        return Ok(false);
    };
    let ev = sign_nip42_auth(signer, url, &ch, now_unix());
    conn.send_text(&format!("[\"AUTH\",{}]", ev.raw_json)).await?;
    loop {
        let txt = conn.recv_text(wait).await.map_err(|e| format!("AUTH wait: {e}"))?;
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
            if let Some(arr) = v.as_array() {
                if arr.first().and_then(|x| x.as_str()) == Some("OK")
                    && arr.get(1).and_then(|x| x.as_str()) == Some(ev.id_hex.as_str())
                {
                    let accepted = arr.get(2).and_then(|x| x.as_bool()).unwrap_or(false);
                    let msg = arr.get(3).and_then(|x| x.as_str()).unwrap_or("");
                    return if accepted {
                        Ok(true)
                    } else {
                        Err(format!("AUTH refused: {msg}"))
                    };
                }
            }
        }
    }
}
