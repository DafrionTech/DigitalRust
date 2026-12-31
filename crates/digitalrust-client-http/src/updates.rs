//! What a server tells its clients (ADR-035): what the caller may do, and what changes.

use crate::Http;
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::{Request, StatusCode, header};
use serde_json::Value as Json;
use std::collections::{BTreeSet, VecDeque};
use std::time::Duration;
use tokio::time::timeout;

/// How long a stream may say nothing, its heartbeats included, before it counts as lost: three of
/// the server's.
pub const SILENCE: Duration = Duration::from_secs(45);

/// More than a server of this wire ever sends in one message.
const MAX_MESSAGE: usize = 64 * 1024;

/// What the caller may do with the component now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Permissions {
    /// Every operation the caller may perform; no other is allowed.
    pub operations: BTreeSet<String>,
}

/// Why the server did not tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotTold {
    /// No answer, none in time, or one that says to try again.
    Unreachable,
    /// The server knows nobody by this credential, or lets them do nothing.
    NotAllowed,
    /// The server has no such route: it is older than ADR-035, or the component is not installed.
    Unsupported,
}

/// One message of a component's stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    /// An entity changed: read it again. A repeat has the same `source` and `event`.
    Changed {
        source: String,
        event: String,
        id: String,
        entity_type: String,
        deleted: bool,
    },
    /// Ask for the permissions again.
    Permissions,
}

/// An open stream of [`Update`]s.
pub struct Updates {
    body: Incoming,
    parser: Parser,
    ready: VecDeque<Update>,
}

impl Http {
    /// What the caller may do with the component ([`Http::component`]).
    pub async fn permissions(&self) -> Result<Permissions, NotTold> {
        let path = format!("{}/permissions", self.base);
        let response = timeout(self.timeout, self.told(&path));
        let response = response.await.map_err(|_| NotTold::Unreachable)??;
        let body = timeout(self.timeout, response.collect()).await;
        let body = body.map_err(|_| NotTold::Unreachable)?;
        let body = body.map_err(|_| NotTold::Unreachable)?.to_bytes();
        let answer: Json = serde_json::from_slice(&body).unwrap_or_default();
        // An answer of another shape grants nothing.
        let names = answer["operations"].as_array().into_iter().flatten();
        let operations = names
            .filter_map(|n| n.as_str().map(str::to_owned))
            .collect();
        Ok(Permissions { operations })
    }

    /// Opens the component's stream of changes. Read what is on screen again once it is open: it
    /// says nothing of what changed before.
    pub async fn updates(&self) -> Result<Updates, NotTold> {
        let path = format!("{}/events", self.base);
        let response = timeout(self.timeout, self.told(&path));
        let body = response.await.map_err(|_| NotTold::Unreachable)??;
        Ok(Updates {
            body,
            parser: Parser::default(),
            ready: VecDeque::new(),
        })
    }

    async fn told(&self, path: &str) -> Result<Incoming, NotTold> {
        let mut request = Request::get(path).header(header::HOST, &self.authority);
        if let Some(token) = &self.token {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let request = request
            .body(Full::new(Bytes::new()))
            .map_err(|_| NotTold::Unreachable)?;
        let response = crate::response(&self.authority, request)
            .await
            .ok_or(NotTold::Unreachable)?;
        match response.status() {
            StatusCode::OK => Ok(response.into_body()),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(NotTold::NotAllowed),
            StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED => Err(NotTold::Unsupported),
            _ => Err(NotTold::Unreachable),
        }
    }
}

impl Updates {
    /// The next message. None when the stream ended, broke, or said nothing for [`SILENCE`]: open
    /// another.
    pub async fn next(&mut self) -> Option<Update> {
        loop {
            if let Some(update) = self.ready.pop_front() {
                return Some(update);
            }
            let frame = timeout(SILENCE, self.body.frame()).await.ok()??.ok()?;
            if let Some(data) = frame.data_ref() {
                self.ready.extend(self.parser.feed(data)?);
            }
        }
    }
}

/// Reads `text/event-stream` as it arrives, in pieces cut anywhere.
#[derive(Default)]
struct Parser {
    line: Vec<u8>,
    data: String,
    /// The last line ended in a carriage return, so a line feed that follows ends no other.
    after_cr: bool,
}

impl Parser {
    /// The messages `bytes` complete. None when one is longer than any this wire has.
    fn feed(&mut self, bytes: &[u8]) -> Option<Vec<Update>> {
        let mut updates = Vec::new();
        for &b in bytes {
            let after_cr = std::mem::replace(&mut self.after_cr, b == b'\r');
            match b {
                b'\n' if after_cr => {}
                b'\n' | b'\r' => {
                    let line = std::mem::take(&mut self.line);
                    updates.extend(self.end_line(&String::from_utf8_lossy(&line)));
                }
                _ => self.line.push(b),
            }
            if self.line.len() + self.data.len() > MAX_MESSAGE {
                return None;
            }
        }
        Some(updates)
    }

    fn end_line(&mut self, line: &str) -> Option<Update> {
        if line.is_empty() {
            return update(&std::mem::take(&mut self.data));
        }
        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        // `event` and `id` repeat what the CloudEvent says; a comment has an empty field.
        if field == "data" {
            if !self.data.is_empty() {
                self.data.push('\n');
            }
            self.data.push_str(value.strip_prefix(' ').unwrap_or(value));
        }
        None
    }
}

/// The CloudEvent in `data`; None for one this client does not know, such as a newer server's.
fn update(data: &str) -> Option<Update> {
    let event: Json = serde_json::from_str(data).ok()?;
    let text = |v: &Json| v.as_str().map(str::to_owned);
    match event["type"].as_str()? {
        "entity_changed" => Some(Update::Changed {
            source: text(&event["source"])?,
            event: text(&event["id"])?,
            id: text(&event["data"]["id"])?,
            entity_type: text(&event["data"]["type"])?,
            deleted: event["data"]["change"] == "deleted",
        }),
        "permissions_changed" => Some(Update::Permissions),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STREAM: &str = concat!(
        ": alive\n\n",
        "id: 1\nevent: entity_changed\n",
        "data: {\"type\":\"entity_changed\",\"id\":\"1\",\"source\":\"films\",\n",
        "data: \"data\":{\"id\":\"M\u{e9}\",\"type\":\"Movie\",\"change\":\"deleted\"}}\n\n",
        "data: {\"type\":\"something_newer\"}\r\n\r\n",
        "data:{\"type\":\"permissions_changed\",\"id\":\"2\",\"source\":\"films\"}\r\r",
        "data: {\"type\":\"permissions_changed\"}\n",
    );

    #[test]
    fn a_stream_reads_the_same_wherever_it_is_cut() {
        let changed = Update::Changed {
            source: "films".into(),
            event: "1".into(),
            id: "M\u{e9}".into(),
            entity_type: "Movie".into(),
            deleted: true,
        };
        // The last message has no end yet.
        let expected = [changed, Update::Permissions];
        let bytes = STREAM.as_bytes();
        assert_eq!(Parser::default().feed(bytes).unwrap(), expected);
        for cut in 0..bytes.len() {
            let mut parser = Parser::default();
            let mut got = parser.feed(&bytes[..cut]).unwrap();
            got.extend(parser.feed(&bytes[cut..]).unwrap());
            assert_eq!(got, expected, "cut at {cut}");
        }
    }

    #[test]
    fn a_message_without_end_is_given_up() {
        let mut parser = Parser::default();
        assert_eq!(parser.feed(&vec![b'x'; MAX_MESSAGE]), Some(vec![]));
        assert_eq!(parser.feed(b"x"), None);
    }
}
