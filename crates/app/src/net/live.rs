//! Duplex provisional STT. A socket belongs to exactly one capture worker.
use base64::Engine;
use cantrip_core::ports::{LiveWords, TransportError};
use cantrip_core::speech::Provider;
use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;
use tungstenite::{client::IntoClientRequest, stream::MaybeTlsStream, Message, WebSocket};

struct Session {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    provider: Provider,
}

pub(super) fn connect(provider: Provider, model: &str, key: &str) -> Option<Box<dyn LiveWords>> {
    const DEEPGRAM: &str = concat!(
        "wss://api.deepgram.com/v1/listen?model=nova-3",
        "&encoding=linear16&sample_rate=16000&channels=1&interim_results=true&punctuate=true"
    );
    const ELEVENLABS: &str = concat!(
        "wss://api.elevenlabs.io/v1/speech-to-text/realtime",
        "?model_id=scribe_v2_realtime&audio_format=pcm_16000&commit_strategy=vad"
    );
    let deepgram = DEEPGRAM.replace("nova-3", Provider::Deepgram.model(model));
    let (url, auth, value) = match provider {
        Provider::Deepgram => (deepgram.as_str(), "Authorization", format!("Token {key}")),
        Provider::ElevenLabs => (ELEVENLABS, "xi-api-key", key.to_owned()),
        Provider::OpenRouter => return None,
    };
    let mut request = url.into_client_request().ok()?;
    request.headers_mut().insert(auth, value.parse().ok()?);
    let deadline = Duration::from_secs(5);
    let addresses = (request.uri().host()?, 443).to_socket_addrs().ok()?;
    let tcp = addresses
        .into_iter()
        .find_map(|addr| TcpStream::connect_timeout(&addr, deadline).ok())?;
    tcp.set_read_timeout(Some(deadline)).ok()?;
    tcp.set_write_timeout(Some(deadline)).ok()?;
    let control = tcp.try_clone().ok()?;
    let (socket, _) = tungstenite::client_tls(request, tcp).ok()?;
    control
        .set_read_timeout(Some(Duration::from_millis(15)))
        .ok()?;
    Some(Box::new(Session { socket, provider }))
}

impl LiveWords for Session {
    fn partial(&mut self, pcm: &[u8]) -> Result<Option<String>, TransportError> {
        let failure = || TransportError::Failed("live recognition disconnected".into());
        if !pcm.is_empty() {
            let message = match self.provider {
                Provider::Deepgram => Message::binary(pcm.to_owned()),
                Provider::ElevenLabs => {
                    let encoded = base64::engine::general_purpose::STANDARD.encode(pcm);
                    let body = serde_json::json!({"message_type":"input_audio_chunk","audio_base_64":encoded});
                    Message::text(body.to_string())
                }
                Provider::OpenRouter => unreachable!(),
            };
            self.socket.send(message).map_err(|_| failure())?;
        }
        match self.socket.read() {
            Ok(Message::Text(text)) => {
                let reply: serde_json::Value =
                    serde_json::from_str(&text).map_err(|_| failure())?;
                if reply.get("error").is_some() || reply["type"] == "Error" {
                    return Err(failure());
                }
                let field = if self.provider == Provider::Deepgram {
                    "/channel/alternatives/0/transcript"
                } else {
                    "/text"
                };
                Ok(reply
                    .pointer(field)
                    .and_then(|v| v.as_str())
                    .map(str::to_owned))
            }
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Ok(None)
            }
            Ok(Message::Close(_)) | Err(_) => Err(failure()),
            Ok(_) => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    #[test]
    fn live_sessions_send_pcm_and_read_interim_words() {
        for provider in [Provider::Deepgram, Provider::ElevenLabs] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let server = std::thread::spawn(move || {
                let (tcp, _) = listener.accept().unwrap();
                let mut ws = tungstenite::accept(tcp).unwrap();
                let message = ws.read().unwrap();
                let partial = match provider {
                    Provider::Deepgram => {
                        assert_eq!(message.into_data().as_ref(), [1, 2, 3, 4]);
                        serde_json::json!({"type":"Results","is_final":false,"channel":{"alternatives":[{"transcript":"live words"}]}})
                    }
                    Provider::ElevenLabs => {
                        let body: serde_json::Value =
                            serde_json::from_str(message.to_text().unwrap()).unwrap();
                        assert_eq!(body["message_type"], "input_audio_chunk");
                        assert_eq!(body["audio_base_64"], "AQIDBA==");
                        serde_json::json!({"message_type":"partial_transcript","text":"live words"})
                    }
                    _ => unreachable!(),
                };
                ws.send(Message::text(partial.to_string())).unwrap();
            });
            let tcp = TcpStream::connect(addr).unwrap();
            let (socket, _) =
                tungstenite::client(format!("ws://{addr}"), MaybeTlsStream::Plain(tcp)).unwrap();
            let mut session = Session { socket, provider };
            assert_eq!(
                session.partial(&[1, 2, 3, 4]).unwrap().as_deref(),
                Some("live words")
            );
            server.join().unwrap();
        }
    }
}
