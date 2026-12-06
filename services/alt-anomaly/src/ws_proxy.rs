//! Optional local development proxy. TLS still authenticates Binance end to end.
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_tungstenite::{
    tungstenite::{handshake::client::Response, protocol::WebSocketConfig, Error},
    MaybeTlsStream, WebSocketStream,
};
pub fn local_proxy(raw: &str) -> Result<(String, u16), &'static str> {
    if raw.len() > 256 {
        return Err("invalid_local_proxy");
    }
    let url = url::Url::parse(raw).map_err(|_| "invalid_local_proxy")?;
    if url.scheme() != "http"
        || !matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("invalid_local_proxy");
    }
    let host = match url.host_str().unwrap() {
        "localhost" => "127.0.0.1",
        other => other.trim_matches(['[', ']']),
    };
    Ok((host.into(), url.port().ok_or("proxy_port_required")?))
}
fn invalid() -> Error {
    Error::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        "local_proxy_failed",
    ))
}
pub async fn connect(
    url: &str,
    config: WebSocketConfig,
) -> Result<(WebSocketStream<MaybeTlsStream<TcpStream>>, Response), Error> {
    let Ok(proxy) = std::env::var("BACM_WS_PROXY") else {
        return tokio_tungstenite::connect_async_with_config(url, Some(config), false).await;
    };
    let (host, port) = local_proxy(&proxy).map_err(|_| invalid())?;
    let target = url::Url::parse(url).map_err(|_| invalid())?;
    if target.scheme() != "wss"
        || target.host_str() != Some("fstream.binance.com")
        || target.port_or_known_default() != Some(443)
    {
        return Err(invalid());
    }
    let mut stream = TcpStream::connect((host.as_str(), port)).await?;
    stream
        .write_all(
            b"CONNECT fstream.binance.com:443 HTTP/1.1\r\nHost: fstream.binance.com:443\r\n\r\n",
        )
        .await?;
    let mut header = Vec::new();
    while !header.ends_with(b"\r\n\r\n") {
        if header.len() >= 8192 {
            return Err(invalid());
        }
        header.push(stream.read_u8().await?);
    }
    let head = std::str::from_utf8(&header).map_err(|_| invalid())?;
    let mut status = head.lines().next().unwrap_or("").split_whitespace();
    if !matches!(status.next(), Some("HTTP/1.1" | "HTTP/1.0")) || status.next() != Some("200") {
        return Err(invalid());
    }
    tokio_tungstenite::client_async_tls_with_config(url, stream, Some(config), None).await
}
