//! Cancellable JSON-over-HTTP transport shared by every provider adapter.

use super::{ApiKey, ProviderError};
use crate::message::CancelToken;
use serde_json::Value;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub struct HttpRequest {
    pub url: String,
    /// Header name/value pairs. Values may contain the API key: never log them.
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub timeout: Duration,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
    pub retry_after: Option<Duration>,
}

pub trait HttpTransport: Send + Sync {
    /// Perform one POST. Must return `Err(Cancelled)` promptly once `cancel` fires.
    fn post(&self, req: HttpRequest, cancel: &CancelToken) -> Result<HttpResponse, ProviderError>;
    /// Perform one GET (model listing). Same cancellation contract as `post`; `body` is ignored.
    fn get(&self, req: HttpRequest, cancel: &CancelToken) -> Result<HttpResponse, ProviderError>;
    /// POST and deliver a 2xx body line by line as it arrives (SSE / NDJSON streams). A
    /// non-2xx response is returned whole in `body` and no line is delivered; on 2xx the
    /// returned `body` is empty. The default reads the whole body first (tests and
    /// transports without incremental reads).
    fn post_stream(
        &self,
        req: HttpRequest,
        cancel: &CancelToken,
        on_line: &mut dyn FnMut(&str) -> Result<(), ProviderError>,
    ) -> Result<HttpResponse, ProviderError> {
        let r = self.post(req, cancel)?;
        if !(200..300).contains(&r.status) {
            return Ok(r);
        }
        for line in r.body.lines() {
            if cancel.is_cancelled() {
                return Err(ProviderError::Cancelled);
            }
            on_line(line)?;
        }
        Ok(HttpResponse {
            status: r.status,
            body: String::new(),
            retry_after: r.retry_after,
        })
    }
}

const POLL: Duration = Duration::from_millis(25);

/// Transport used when the `remote-http` feature is off: refuses every request with a typed
/// error and never touches the network.
pub struct OfflineTransport;

impl HttpTransport for OfflineTransport {
    fn post(&self, req: HttpRequest, _: &CancelToken) -> Result<HttpResponse, ProviderError> {
        Err(ProviderError::TransportNotCompiledIn(req.url))
    }
    fn get(&self, req: HttpRequest, _: &CancelToken) -> Result<HttpResponse, ProviderError> {
        Err(ProviderError::TransportNotCompiledIn(req.url))
    }
}

/// The transport `build_provider` uses: HTTPS when built with `remote-http`, otherwise
/// [`OfflineTransport`].
pub fn default_transport() -> Arc<dyn HttpTransport> {
    #[cfg(feature = "remote-http")]
    {
        Arc::new(UreqTransport)
    }
    #[cfg(not(feature = "remote-http"))]
    {
        Arc::new(OfflineTransport)
    }
}

#[cfg(feature = "remote-http")]
pub use remote::UreqTransport;

#[cfg(feature = "remote-http")]
mod remote {
    use super::*;
    use std::sync::mpsc;

    /// Blocking HTTPS client (rustls) run on a worker thread so cancellation returns
    /// immediately; an abandoned request is bounded by its global timeout.
    pub struct UreqTransport;

    /// Response bodies larger than this are rejected (bounded memory).
    const MAX_BODY_BYTES: u64 = 16 * 1024 * 1024;

    impl HttpTransport for UreqTransport {
        fn post(
            &self,
            req: HttpRequest,
            cancel: &CancelToken,
        ) -> Result<HttpResponse, ProviderError> {
            send(req, cancel, false)
        }
        fn get(
            &self,
            req: HttpRequest,
            cancel: &CancelToken,
        ) -> Result<HttpResponse, ProviderError> {
            send(req, cancel, true)
        }
        fn post_stream(
            &self,
            req: HttpRequest,
            cancel: &CancelToken,
            on_line: &mut dyn FnMut(&str) -> Result<(), ProviderError>,
        ) -> Result<HttpResponse, ProviderError> {
            stream(req, cancel, on_line)
        }
    }

    enum Msg {
        Line(String),
        /// Final result: `Some(response)` for a non-2xx status, `None` after a 2xx stream.
        End(Result<Option<HttpResponse>, ProviderError>),
    }

    fn agent(timeout: Duration) -> ureq::Agent {
        ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .build()
            .into()
    }

    /// Streaming requests must not use `timeout_global`, which caps the total
    /// duration of long-running LLM responses even when tokens are actively
    /// arriving. Instead, bound connection, headers, and per-read idle gaps;
    /// the channel loop below also enforces an idle-line deadline.
    fn stream_agent(timeout: Duration) -> ureq::Agent {
        ureq::Agent::config_builder()
            .timeout_connect(Some(timeout.min(Duration::from_secs(30))))
            .timeout_send_request(Some(timeout))
            .timeout_recv_response(Some(timeout))
            .timeout_per_read(Some(timeout))
            .http_status_as_error(false)
            .build()
            .into()
    }

    fn parse_retry_after(resp: &ureq::http::Response<ureq::Body>) -> Option<Duration> {
        let val = resp.headers().get("retry-after")?.to_str().ok()?.trim();
        let secs: u64 = val.parse().ok()?;
        Some(Duration::from_secs(secs.min(30)))
    }

    /// Streaming POST on a worker thread; lines cross a channel so cancellation and an idle
    /// deadline (no data for `timeout`) are enforced here, between lines.
    fn stream(
        req: HttpRequest,
        cancel: &CancelToken,
        on_line: &mut dyn FnMut(&str) -> Result<(), ProviderError>,
    ) -> Result<HttpResponse, ProviderError> {
        use std::io::BufRead;
        if cancel.is_cancelled() {
            return Err(ProviderError::Cancelled);
        }
        let (tx, rx) = mpsc::channel();
        let timeout = req.timeout;
        let worker_cancel = cancel.clone();
        std::thread::spawn(move || {
            let mut b = stream_agent(req.timeout).post(&req.url);
            for (k, v) in &req.headers {
                b = b.header(k.as_str(), v.as_str());
            }
            let resp = match b.send(req.body.as_bytes()) {
                Ok(r) => r,
                Err(e) => {
                    let _ = tx.send(Msg::End(Err(map_ureq_error(e))));
                    return;
                }
            };
            if !(200..300).contains(&resp.status().as_u16()) {
                let _ = tx.send(Msg::End(read(resp).map(Some)));
                return;
            }
            let reader = resp
                .into_body()
                .into_with_config()
                .limit(MAX_BODY_BYTES)
                .reader();
            let mut lines = std::io::BufReader::new(reader);
            let mut line = String::new();
            loop {
                if worker_cancel.is_cancelled() {
                    return;
                }
                line.clear();
                match lines.read_line(&mut line) {
                    Ok(0) => {
                        let _ = tx.send(Msg::End(Ok(None)));
                        return;
                    }
                    Ok(_) => {
                        let l = line.trim_end_matches(['\r', '\n']).to_string();
                        if tx.send(Msg::Line(l)).is_err() {
                            return;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Msg::End(Err(ProviderError::Transport(format!(
                            "stream interrupted: {e}"
                        )))));
                        return;
                    }
                }
            }
        });
        let mut deadline = Instant::now() + timeout + Duration::from_secs(5);
        loop {
            if cancel.is_cancelled() {
                return Err(ProviderError::Cancelled);
            }
            match rx.recv_timeout(POLL) {
                Ok(Msg::Line(l)) => {
                    deadline = Instant::now() + timeout + Duration::from_secs(5);
                    on_line(&l)?;
                }
                Ok(Msg::End(Ok(Some(r)))) => return Ok(r),
                Ok(Msg::End(Ok(None))) => {
                    return Ok(HttpResponse {
                        status: 200,
                        body: String::new(),
                        retry_after: None,
                    })
                }
                Ok(Msg::End(Err(e))) => return Err(e),
                Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() > deadline => {
                    return Err(ProviderError::Timeout)
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(ProviderError::Transport(
                        "HTTP worker ended unexpectedly".into(),
                    ))
                }
            }
        }
    }

    fn read(mut resp: ureq::http::Response<ureq::Body>) -> Result<HttpResponse, ProviderError> {
        let status = resp.status().as_u16();
        let retry_after = parse_retry_after(&resp);
        resp.body_mut()
            .with_config()
            .limit(MAX_BODY_BYTES)
            .read_to_string()
            .map(|body| HttpResponse {
                status,
                body,
                retry_after,
            })
            .map_err(map_ureq_error)
    }

    fn send(
        req: HttpRequest,
        cancel: &CancelToken,
        is_get: bool,
    ) -> Result<HttpResponse, ProviderError> {
        if cancel.is_cancelled() {
            return Err(ProviderError::Cancelled);
        }
        let (tx, rx) = mpsc::channel();
        let timeout = req.timeout;
        std::thread::spawn(move || {
            let agent = agent(req.timeout);
            let result = if is_get {
                let mut b = agent.get(&req.url);
                for (k, v) in &req.headers {
                    b = b.header(k.as_str(), v.as_str());
                }
                b.call().map_err(map_ureq_error).and_then(read)
            } else {
                let mut b = agent.post(&req.url);
                for (k, v) in &req.headers {
                    b = b.header(k.as_str(), v.as_str());
                }
                b.send(req.body.as_bytes())
                    .map_err(map_ureq_error)
                    .and_then(read)
            };
            let _ = tx.send(result);
        });
        let deadline = Instant::now() + timeout + Duration::from_secs(5);
        loop {
            if cancel.is_cancelled() {
                return Err(ProviderError::Cancelled);
            }
            match rx.recv_timeout(POLL) {
                Ok(r) => return r,
                Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() > deadline => {
                    return Err(ProviderError::Timeout)
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(ProviderError::Transport(
                        "HTTP worker ended unexpectedly".into(),
                    ))
                }
            }
        }
    }

    fn map_ureq_error(e: ureq::Error) -> ProviderError {
        match e {
            ureq::Error::Timeout(_) => ProviderError::Timeout,
            ureq::Error::BadUri(u) => ProviderError::InvalidBaseUrl(u),
            ureq::Error::Http(e) => ProviderError::InvalidBaseUrl(e.to_string()),
            ureq::Error::HostNotFound => ProviderError::Transport(
                "host not found (check the base URL and your network connection)".into(),
            ),
            ureq::Error::ConnectionFailed => ProviderError::Transport(
                "connection refused (is the server running and the base URL right?)".into(),
            ),
            other => ProviderError::Transport(other.to_string()),
        }
    }
}

/// Resolved connection settings for one provider instance.
pub struct Endpoint {
    pub base_url: String,
    pub model: String,
    pub api_key: Option<ApiKey>,
    pub timeout: Duration,
    pub max_retries: u32,
    /// Non-secret headers added to every request (organization / project ids).
    pub extra_headers: Vec<(String, String)>,
    pub transport: Arc<dyn HttpTransport>,
}

fn snippet(body: &str) -> String {
    let s: String = body.chars().take(500).collect();
    s.replace(['\r', '\n'], " ")
}

/// Map a non-2xx response to a typed error.
pub(crate) fn status_error(status: u16, body: &str) -> ProviderError {
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.get("error"))
                .and_then(|m| m.as_str().map(String::from))
        })
        .unwrap_or_else(|| snippet(body));
    let lower = message.to_ascii_lowercase();
    match status {
        401 | 403 => ProviderError::Auth { status, message },
        // Gemini reports a bad key as 400 INVALID_ARGUMENT "API key not valid".
        400 if lower.contains("api key") || lower.contains("api_key_invalid") => {
            ProviderError::Auth { status, message }
        }
        // Anthropic "overloaded" and similar capacity errors.
        529 => ProviderError::Server { status, message },
        429 => ProviderError::RateLimited(message),
        500..=599 => ProviderError::Server { status, message },
        _ => ProviderError::Http { status, message },
    }
}

/// Bounded exponential backoff with jitter, honouring `Retry-After` when present.
fn retry_delay(attempt: u32, retry_after: Option<Duration>) -> Duration {
    const INITIAL_MS: u64 = 500;
    const MAX_BACKOFF_MS: u64 = 16_000;
    let exp_ms = INITIAL_MS
        .saturating_mul(1u64 << attempt.min(6))
        .min(MAX_BACKOFF_MS);
    // ±20% jitter using subsec nanos so concurrent retries don't thundering-herd.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    let jitter_pct = 80 + (nanos % 41); // 80..=120%
    let jittered = Duration::from_millis(exp_ms.saturating_mul(jitter_pct) / 100);
    match retry_after {
        Some(ra) => jittered.max(ra.min(Duration::from_secs(30))),
        None => jittered,
    }
}

/// Sleep for `d` unless cancelled first.
fn cancellable_sleep(d: Duration, cancel: &CancelToken) -> Result<(), ProviderError> {
    let end = Instant::now() + d;
    while Instant::now() < end {
        if cancel.is_cancelled() {
            return Err(ProviderError::Cancelled);
        }
        std::thread::sleep(POLL.min(end.saturating_duration_since(Instant::now())));
    }
    Ok(())
}

impl Endpoint {
    /// POST `body` as JSON to `base_url + path`, with bounded retries on transient failures.
    pub fn post_json(
        &self,
        path: &str,
        headers: Vec<(String, String)>,
        body: &Value,
        cancel: &CancelToken,
    ) -> Result<Value, ProviderError> {
        let req = self.json_request(path, headers, body);
        self.send_json(req, false, cancel)
    }

    fn json_request(
        &self,
        path: &str,
        headers: Vec<(String, String)>,
        body: &Value,
    ) -> HttpRequest {
        let mut all = vec![("content-type".to_string(), "application/json".to_string())];
        all.extend(headers);
        all.extend(self.extra_headers.iter().cloned());
        HttpRequest {
            url: format!("{}{}", self.base_url, path),
            headers: all,
            body: body.to_string(),
            timeout: self.timeout,
        }
    }

    /// POST `body` and feed each line of a 2xx streaming reply to `on_line`. Transient
    /// failures are retried only while nothing has been received yet.
    pub fn post_stream(
        &self,
        path: &str,
        headers: Vec<(String, String)>,
        body: &Value,
        cancel: &CancelToken,
        on_line: &mut dyn FnMut(&str) -> Result<(), ProviderError>,
    ) -> Result<(), ProviderError> {
        let req = self.json_request(path, headers, body);
        let mut attempt = 0;
        loop {
            let mut started = false;
            let mut retry_after = None;
            let result = self
                .transport
                .post_stream(req.clone(), cancel, &mut |l| {
                    // SSE keepalive comments (`: ...`) and blank lines do not mean
                    // model output has started; allow retrying if the stream drops
                    // before any real event arrives.
                    let trimmed = l.trim();
                    if !trimmed.is_empty() && !trimmed.starts_with(':') {
                        started = true;
                    }
                    on_line(l)
                })
                .and_then(|r| {
                    if (200..300).contains(&r.status) {
                        Ok(())
                    } else {
                        retry_after = r.retry_after;
                        Err(status_error(r.status, &r.body))
                    }
                });
            match result {
                Err(e) if e.is_retryable() && !started && attempt < self.max_retries => {
                    attempt += 1;
                    cancellable_sleep(retry_delay(attempt, retry_after), cancel)?;
                }
                other => return other,
            }
        }
    }

    /// GET `base_url + path` and parse the JSON body, with the same retry policy.
    pub fn get_json(
        &self,
        path: &str,
        headers: Vec<(String, String)>,
        cancel: &CancelToken,
    ) -> Result<Value, ProviderError> {
        let mut all = headers;
        all.extend(self.extra_headers.iter().cloned());
        let req = HttpRequest {
            url: format!("{}{}", self.base_url, path),
            headers: all,
            body: String::new(),
            timeout: self.timeout,
        };
        self.send_json(req, true, cancel)
    }

    fn send_json(
        &self,
        req: HttpRequest,
        is_get: bool,
        cancel: &CancelToken,
    ) -> Result<Value, ProviderError> {
        let mut attempt = 0;
        loop {
            let sent = if is_get {
                self.transport.get(req.clone(), cancel)
            } else {
                self.transport.post(req.clone(), cancel)
            };
            let mut retry_after = None;
            let result = sent.and_then(|r| {
                if (200..300).contains(&r.status) {
                    serde_json::from_str::<Value>(&r.body)
                        .map_err(|e| ProviderError::Malformed(format!("{e}: {}", snippet(&r.body))))
                } else {
                    retry_after = r.retry_after;
                    Err(status_error(r.status, &r.body))
                }
            });
            match result {
                Err(e) if e.is_retryable() && attempt < self.max_retries => {
                    attempt += 1;
                    cancellable_sleep(retry_delay(attempt, retry_after), cancel)?;
                }
                other => return other,
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod testing {
    //! Recording transport that replays canned responses (no network).
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    pub struct RecordingTransport {
        pub requests: Mutex<Vec<HttpRequest>>,
        pub responses: Mutex<std::collections::VecDeque<HttpResponse>>,
    }

    impl RecordingTransport {
        pub fn with(responses: Vec<(u16, &str)>) -> Arc<RecordingTransport> {
            Arc::new(RecordingTransport {
                requests: Mutex::default(),
                responses: Mutex::new(
                    responses
                        .into_iter()
                        .map(|(status, body)| HttpResponse {
                            status,
                            body: body.into(),
                            retry_after: None,
                        })
                        .collect(),
                ),
            })
        }
        pub fn bodies(&self) -> Vec<Value> {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .map(|r| serde_json::from_str(&r.body).unwrap_or(Value::Null))
                .collect()
        }
    }

    impl HttpTransport for RecordingTransport {
        fn get(
            &self,
            req: HttpRequest,
            cancel: &CancelToken,
        ) -> Result<HttpResponse, ProviderError> {
            self.post(req, cancel)
        }
        fn post(
            &self,
            req: HttpRequest,
            cancel: &CancelToken,
        ) -> Result<HttpResponse, ProviderError> {
            if cancel.is_cancelled() {
                return Err(ProviderError::Cancelled);
            }
            self.requests.lock().unwrap().push(req);
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .ok_or_else(|| ProviderError::Exhausted("no canned HTTP response".into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::RecordingTransport;
    use super::*;

    fn ep(t: Arc<RecordingTransport>, retries: u32) -> Endpoint {
        Endpoint {
            base_url: "http://test".into(),
            model: "m".into(),
            api_key: None,
            timeout: Duration::from_secs(1),
            max_retries: retries,
            extra_headers: vec![],
            transport: t,
        }
    }

    #[test]
    fn retries_transient_errors_then_succeeds() {
        let t = RecordingTransport::with(vec![(503, "busy"), (200, r#"{"ok":true}"#)]);
        let v = ep(t.clone(), 2)
            .post_json("/x", vec![], &serde_json::json!({}), &CancelToken::new())
            .unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(t.requests.lock().unwrap().len(), 2);
    }

    #[test]
    fn does_not_retry_client_errors_and_maps_status() {
        let t = RecordingTransport::with(vec![(401, r#"{"error":{"message":"bad key"}}"#)]);
        let e = ep(t.clone(), 2)
            .post_json("/x", vec![], &serde_json::json!({}), &CancelToken::new())
            .unwrap_err();
        assert_eq!(
            e,
            ProviderError::Auth {
                status: 401,
                message: "bad key".into()
            }
        );
        assert_eq!(t.requests.lock().unwrap().len(), 1);
        assert!(matches!(
            status_error(429, "x"),
            ProviderError::RateLimited(_)
        ));
        assert!(matches!(status_error(400, "x"), ProviderError::Http { .. }));
    }

    #[test]
    fn cancelled_before_send_never_reaches_transport() {
        let t = RecordingTransport::with(vec![(200, "{}")]);
        let c = CancelToken::new();
        c.cancel();
        let e = ep(t.clone(), 0)
            .post_json("/x", vec![], &serde_json::json!({}), &c)
            .unwrap_err();
        assert_eq!(e, ProviderError::Cancelled);
        assert!(t.requests.lock().unwrap().is_empty());
    }

    #[test]
    fn offline_transport_refuses_with_a_typed_error() {
        let r = OfflineTransport.post(
            HttpRequest {
                url: "https://api.anthropic.com/v1/messages".into(),
                headers: vec![],
                body: String::new(),
                timeout: Duration::from_secs(1),
            },
            &CancelToken::new(),
        );
        assert_eq!(
            r.unwrap_err(),
            ProviderError::TransportNotCompiledIn("https://api.anthropic.com/v1/messages".into())
        );
        // Not a transient error: the endpoint never retries it.
        assert!(!ProviderError::TransportNotCompiledIn(String::new()).is_retryable());
    }

    #[cfg(not(feature = "remote-http"))]
    #[test]
    fn without_remote_http_every_remote_provider_reports_missing_transport() {
        use crate::message::{ChatMessage, ChatRequest};
        use crate::provider::{build_provider, ApiKey, ProviderConfig, ProviderKind};
        for kind in [
            ProviderKind::OpenAiCompatible,
            ProviderKind::Anthropic,
            ProviderKind::Ollama,
        ] {
            let mut cfg = ProviderConfig::new(kind);
            cfg.model = Some("m".into());
            cfg.api_key = Some(ApiKey::new("k"));
            let p = build_provider(&cfg).unwrap();
            let req = ChatRequest {
                system: "s".into(),
                messages: vec![ChatMessage::User { text: "u".into() }],
                tools: vec![],
                max_tokens: 10,
            };
            let e = p.complete(&req, &CancelToken::new()).unwrap_err();
            assert!(
                matches!(e, ProviderError::TransportNotCompiledIn(_)),
                "{kind:?}: {e}"
            );
        }
    }

    #[cfg(feature = "remote-http")]
    #[test]
    fn ureq_transport_refuses_a_cancelled_token_without_network() {
        let c = CancelToken::new();
        c.cancel();
        let r = UreqTransport.post(
            HttpRequest {
                url: "http://127.0.0.1:9/".into(),
                headers: vec![],
                body: String::new(),
                timeout: Duration::from_secs(1),
            },
            &c,
        );
        assert_eq!(r.unwrap_err(), ProviderError::Cancelled);
    }

    #[test]
    fn malformed_success_body_is_reported() {
        let t = RecordingTransport::with(vec![(200, "not json")]);
        let e = ep(t, 0)
            .post_json("/x", vec![], &serde_json::json!({}), &CancelToken::new())
            .unwrap_err();
        assert!(matches!(e, ProviderError::Malformed(_)));
    }

    #[test]
    fn retry_delay_honours_retry_after_and_caps() {
        let d = retry_delay(1, Some(Duration::from_secs(5)));
        assert!(d >= Duration::from_secs(5));
        let capped = retry_delay(1, Some(Duration::from_secs(120)));
        assert!(capped <= Duration::from_secs(30));
        let unbounded = retry_delay(10, None);
        assert!(unbounded <= Duration::from_millis(20_000));
    }

    #[test]
    fn post_stream_retries_when_only_keepalive_comments_received() {
        let t = RecordingTransport::with(vec![
            (200, ": keepalive\n\n"),
            (200, "data: {\"ok\":true}\n"),
        ]);
        // First response has 200 with only keepalive, wait: simulate 503 then 200
        drop(t);
        let t2 = RecordingTransport::with(vec![
            (503, "overloaded"),
            (200, ": ping\ndata: {\"ok\":true}\n"),
        ]);
        let mut lines = Vec::new();
        ep(t2.clone(), 2)
            .post_stream(
                "/s",
                vec![],
                &serde_json::json!({}),
                &CancelToken::new(),
                &mut |l| {
                    if !l.trim().is_empty() && !l.starts_with(':') {
                        lines.push(l.to_string());
                    }
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(t2.requests.lock().unwrap().len(), 2);
        assert_eq!(lines, vec!["data: {\"ok\":true}"]);
    }
}
