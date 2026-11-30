use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};
use serde_json::Value;

#[derive(Debug)]
struct NoVerifier;

impl ServerCertVerifier for NoVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![
            SignatureScheme::RSA_PKCS1_SHA256,
            SignatureScheme::ECDSA_NISTP256_SHA256,
            SignatureScheme::RSA_PSS_SHA256,
            SignatureScheme::ED25519,
            SignatureScheme::RSA_PKCS1_SHA384,
            SignatureScheme::ECDSA_NISTP384_SHA384,
            SignatureScheme::RSA_PSS_SHA384,
            SignatureScheme::RSA_PKCS1_SHA512,
            SignatureScheme::RSA_PSS_SHA512,
            SignatureScheme::RSA_PKCS1_SHA1,
        ]
    }
}

/// Decoded Google Cast v2 protocol message.
pub struct CastMessage {
    pub source_id: String,
    pub destination_id: String,
    pub namespace: String,
    pub payload_utf8: String,
}

fn push_varint(buf: &mut Vec<u8>, mut v: usize) {
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            buf.push(byte);
            break;
        } else {
            buf.push(byte | 0x80);
        }
    }
}

fn push_str_field(buf: &mut Vec<u8>, field_num: u8, s: &str) {
    buf.push((field_num << 3) | 2);
    push_varint(buf, s.len());
    buf.extend_from_slice(s.as_bytes());
}

fn encode_cast_message(msg: &CastMessage) -> Vec<u8> {
    let mut body = Vec::with_capacity(64 + msg.payload_utf8.len());
    // field 1: protocol_version = 0
    body.push(0x08);
    body.push(0x00);
    push_str_field(&mut body, 2, &msg.source_id);
    push_str_field(&mut body, 3, &msg.destination_id);
    push_str_field(&mut body, 4, &msg.namespace);
    // field 5: payload_type = 0 (STRING)
    body.push(0x28);
    body.push(0x00);
    push_str_field(&mut body, 6, &msg.payload_utf8);

    let mut frame = Vec::with_capacity(4 + body.len());
    frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
    frame.extend_from_slice(&body);
    frame
}

fn read_varint(data: &[u8], pos: &mut usize) -> Option<usize> {
    let mut res = 0usize;
    let mut shift = 0usize;
    while *pos < data.len() {
        let b = data[*pos];
        *pos += 1;
        res |= ((b & 0x7f) as usize) << shift;
        if b & 0x80 == 0 {
            return Some(res);
        }
        shift += 7;
        if shift >= 63 {
            return None;
        }
    }
    None
}

fn decode_cast_message(data: &[u8]) -> Option<CastMessage> {
    let mut pos = 0usize;
    let mut source_id = String::new();
    let mut destination_id = String::new();
    let mut namespace = String::new();
    let mut payload_utf8 = String::new();

    while pos < data.len() {
        let tag = read_varint(data, &mut pos)?;
        let field_num = (tag >> 3) as u8;
        let wire_type = (tag & 0x07) as u8;
        match wire_type {
            0 => {
                let _ = read_varint(data, &mut pos)?;
            }
            2 => {
                let len = read_varint(data, &mut pos)?;
                if pos + len > data.len() {
                    return None;
                }
                let slice = &data[pos..pos + len];
                pos += len;
                let s = String::from_utf8_lossy(slice).to_string();
                match field_num {
                    2 => source_id = s,
                    3 => destination_id = s,
                    4 => namespace = s,
                    6 => payload_utf8 = s,
                    _ => {}
                }
            }
            _ => return None,
        }
    }

    Some(CastMessage {
        source_id,
        destination_id,
        namespace,
        payload_utf8,
    })
}

/// TLS socket implementing the Google Cast v2 wire framing and command helpers.
pub struct CastSocket {
    stream: StreamOwned<ClientConnection, TcpStream>,
    next_req_id: u32,
    read_buf: Vec<u8>,
}

impl CastSocket {
    pub fn connect(host: &str, port: u16) -> io::Result<Self> {
        let addr_str = format!("{}:{}", host, port);
        let addr: SocketAddr = addr_str
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "No address"))?;

        let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(4))?;
        tcp.set_read_timeout(Some(Duration::from_millis(200)))?;
        tcp.set_write_timeout(Some(Duration::from_secs(3)))?;

        let config = ClientConfig::builder()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(NoVerifier))
            .with_no_client_auth();

        let server_name = ServerName::try_from(host.to_string())
            .unwrap_or_else(|_| ServerName::try_from("chromecast.local".to_string()).unwrap());

        let conn = ClientConnection::new(Arc::new(config), server_name)
            .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

        let mut sock = Self {
            stream: StreamOwned::new(conn, tcp),
            next_req_id: 1,
            read_buf: Vec::with_capacity(8192),
        };

        sock.send_connect("receiver-0")?;
        Ok(sock)
    }

    fn alloc_req_id(&mut self) -> u32 {
        let id = self.next_req_id;
        self.next_req_id = self.next_req_id.wrapping_add(1).max(1);
        id
    }

    pub fn send_raw(&mut self, dest: &str, namespace: &str, payload: &Value) -> io::Result<()> {
        let msg = CastMessage {
            source_id: "sender-0".to_string(),
            destination_id: dest.to_string(),
            namespace: namespace.to_string(),
            payload_utf8: payload.to_string(),
        };
        let frame = encode_cast_message(&msg);
        self.stream.write_all(&frame)?;
        self.stream.flush()
    }

    pub fn send_connect(&mut self, dest: &str) -> io::Result<()> {
        self.send_raw(
            dest,
            "urn:x-cast:com.google.cast.tp.connection",
            &serde_json::json!({ "type": "CONNECT" }),
        )
    }

    pub fn send_ping(&mut self) -> io::Result<()> {
        self.send_raw(
            "receiver-0",
            "urn:x-cast:com.google.cast.tp.heartbeat",
            &serde_json::json!({ "type": "PING" }),
        )
    }

    pub fn send_pong(&mut self) -> io::Result<()> {
        self.send_raw(
            "receiver-0",
            "urn:x-cast:com.google.cast.tp.heartbeat",
            &serde_json::json!({ "type": "PONG" }),
        )
    }

    pub fn request_receiver_status(&mut self) -> io::Result<()> {
        let req_id = self.alloc_req_id();
        self.send_raw(
            "receiver-0",
            "urn:x-cast:com.google.cast.receiver",
            &serde_json::json!({ "type": "GET_STATUS", "requestId": req_id }),
        )
    }

    pub fn request_media_status(&mut self, dest: &str) -> io::Result<()> {
        let req_id = self.alloc_req_id();
        self.send_raw(
            dest,
            "urn:x-cast:com.google.cast.media",
            &serde_json::json!({ "type": "GET_STATUS", "requestId": req_id }),
        )
    }

    pub fn send_media_cmd(
        &mut self,
        dest: &str,
        cmd_type: &str,
        media_session_id: i64,
        extra: Option<(&str, Value)>,
    ) -> io::Result<()> {
        let req_id = self.alloc_req_id();
        let mut obj = serde_json::json!({
            "type": cmd_type,
            "requestId": req_id,
            "mediaSessionId": media_session_id
        });
        if let Some((k, v)) = extra {
            obj[k] = v;
        }
        self.send_raw(dest, "urn:x-cast:com.google.cast.media", &obj)
    }

    pub fn set_volume(&mut self, level: f32) -> io::Result<()> {
        let req_id = self.alloc_req_id();
        self.send_raw(
            "receiver-0",
            "urn:x-cast:com.google.cast.receiver",
            &serde_json::json!({
                "type": "SET_VOLUME",
                "requestId": req_id,
                "volume": { "level": level }
            }),
        )
    }

    pub fn set_muted(&mut self, muted: bool) -> io::Result<()> {
        let req_id = self.alloc_req_id();
        self.send_raw(
            "receiver-0",
            "urn:x-cast:com.google.cast.receiver",
            &serde_json::json!({
                "type": "SET_VOLUME",
                "requestId": req_id,
                "volume": { "muted": muted }
            }),
        )
    }

    pub fn stop_app(&mut self, session_id: &str) -> io::Result<()> {
        let req_id = self.alloc_req_id();
        self.send_raw(
            "receiver-0",
            "urn:x-cast:com.google.cast.receiver",
            &serde_json::json!({
                "type": "STOP",
                "requestId": req_id,
                "sessionId": session_id
            }),
        )
    }

    /// Reads one complete CastMessage if available without corrupting the TLS stream on timeout.
    pub fn try_read(&mut self) -> io::Result<Option<CastMessage>> {
        // First check if we already have a complete frame buffered
        if let Some(msg) = self.try_pop_frame()? {
            return Ok(Some(msg));
        }

        let mut tmp = [0u8; 4096];
        match self.stream.read(&mut tmp) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Connection closed",
                ));
            }
            Ok(n) => {
                self.read_buf.extend_from_slice(&tmp[..n]);
                self.try_pop_frame()
            }
            Err(e)
                if e.kind() == io::ErrorKind::WouldBlock
                    || e.kind() == io::ErrorKind::TimedOut =>
            {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    fn try_pop_frame(&mut self) -> io::Result<Option<CastMessage>> {
        if self.read_buf.len() < 4 {
            return Ok(None);
        }
        let len = u32::from_be_bytes([
            self.read_buf[0],
            self.read_buf[1],
            self.read_buf[2],
            self.read_buf[3],
        ]) as usize;

        if len == 0 || len > 1024 * 1024 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Bad frame size"));
        }
        if self.read_buf.len() < 4 + len {
            return Ok(None);
        }

        let body: Vec<u8> = self.read_buf.drain(..4 + len).skip(4).collect();
        Ok(decode_cast_message(&body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_roundtrip() {
        let original = CastMessage {
            source_id: "sender-0".to_string(),
            destination_id: "receiver-0".to_string(),
            namespace: "urn:x-cast:com.google.cast.receiver".to_string(),
            payload_utf8: r#"{"type":"GET_STATUS","requestId":1}"#.to_string(),
        };

        let frame = encode_cast_message(&original);
        assert!(frame.len() > 4);

        let body_len = u32::from_be_bytes([frame[0], frame[1], frame[2], frame[3]]) as usize;
        assert_eq!(body_len + 4, frame.len());

        let decoded = decode_cast_message(&frame[4..]).expect("should decode CastMessage");
        assert_eq!(decoded.source_id, original.source_id);
        assert_eq!(decoded.destination_id, original.destination_id);
        assert_eq!(decoded.namespace, original.namespace);
        assert_eq!(decoded.payload_utf8, original.payload_utf8);
    }
}
