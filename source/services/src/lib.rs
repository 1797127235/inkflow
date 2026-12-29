//! Each task owns a project snapshot and its input, including optional audio.
//! Dropping the per-composition receiver also cancels outstanding HTTP futures.
use futures_util::{
    StreamExt,
    stream::{self, BoxStream},
};
use psychoscript::{
    HostFunction, HostValue, HttpBody, Limits, Runtime, StreamingResponse, TypedArray, TypedKind,
};
use reqwest::{Client, Method, header::CONTENT_TYPE};
use serde_json::Value;
use std::{
    path::PathBuf,
    sync::{Arc, LazyLock, mpsc},
    time::Duration,
};
use tokio::{
    task::JoinHandle,
    time::{sleep, timeout},
};

pub mod native;
#[path = "../../plugins/project.rs"]
pub mod project;
pub mod resources;
pub mod socket;
#[cfg(windows)]
mod worker_job;
// Last observation only. No surface names, input text or plugin data.
pub fn save_memory_sample(home: &std::path::Path, name: &str, mut value: Value) {
    use std::io::Write;
    let dir = home.join("status");
    value["pid"] = std::process::id().into();
    value["sampledAt"] = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .into();
    if std::fs::create_dir_all(&dir).is_ok()
        && let Ok(mut file) = tempfile::NamedTempFile::new_in(&dir)
        && write!(file, "{value}").is_ok()
    {
        let _ = file.persist(dir.join(format!("memory-{name}.json")));
    }
}
pub fn memory_sample(home: &std::path::Path, name: &str) -> Value {
    let path = home.join("status").join(format!("memory-{name}.json"));
    if !path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 1024)
    {
        return Value::Null;
    }
    let Ok(data) = std::fs::read(path) else {
        return Value::Null;
    };
    let Ok(value) = serde_json::from_slice::<Value>(&data) else {
        return Value::Null;
    };
    let mut result = serde_json::json!({});
    for key in [
        "pid",
        "sampledAt",
        "scriptLiveBytes",
        "scriptAllocatedBytes",
        "scriptHostBytes",
        "rendererBytes",
        "idleLayerBudgetBytes",
        "rendererBytesBeforeTrim",
        "scriptLiveBytesBeforeTrim",
    ] {
        if let Some(n) = value[key].as_u64() {
            result[key] = n.into();
        }
    }
    for key in ["vulkanDirect", "pressureTrim"] {
        if let Some(flag) = value[key].as_bool() {
            result[key] = flag.into();
        }
    }
    result
}

pub fn connections(work: &std::path::Path) -> Value {
    std::fs::read(work.join("services.json"))
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default()
}
type Response = Result<String, &'static str>;
static POOL: LazyLock<Option<tokio::runtime::Runtime>> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .ok()
});
static CLIENT: LazyLock<Option<Client>> = LazyLock::new(|| {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()
});
static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(8);

// PsychoScript owns JS stream semantics. Keep the HTTP permit until EOF or cancellation.
struct Body(Option<BoxStream<'static, Result<Vec<u8>, &'static str>>>);
impl HttpBody for Body {
    fn poll_chunk(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<Vec<u8>, HostValue>>> {
        let Some(stream) = self.0.as_mut() else {
            return std::task::Poll::Ready(None);
        };
        stream
            .poll_next_unpin(cx)
            .map(|chunk| chunk.map(|r| r.map_err(HostValue::from)))
    }
    fn cancel(&mut self, _: HostValue) {
        self.0 = None;
    }
}
/// A recording or a single chunk. Only the originating service VM receives it.
/// The typed-array bridge transfers the sample allocation without JSON expansion.
pub struct Audio {
    pub bytes: Vec<u8>,
    pub format: &'static str,
    pub sample_rate: u32,
    pub samples: usize,
    pub index: u32,
}
impl Audio {
    fn into_script(self) -> HostValue {
        let bytes = TypedArray::new(TypedKind::U8, self.bytes).expect("byte-aligned");
        HostValue::object([
            ("bytes", HostValue::TypedArray(bytes)),
            ("format", self.format.into()),
            ("sampleRate", (self.sample_rate as f64).into()),
            ("channels", 1.0.into()),
            ("samples", (self.samples as f64).into()),
            (
                "durationMs",
                (self.samples as f64 * 1000. / self.sample_rate as f64).into(),
            ),
            ("index", (self.index as f64).into()),
        ])
    }
}

struct Calls {
    workers: Option<native::Workers>,
    failure: std::sync::Mutex<Option<&'static str>>,
    home: PathBuf,
    jobs: Arc<Value>,
    connections: Value,
    remaining: std::sync::atomic::AtomicUsize,
    request_limit: usize,
}
impl Calls {
    async fn send(
        &self,
        id: &str,
        value: HostValue,
        content_type: Option<&str>,
    ) -> Result<(u16, Body), &'static str> {
        let (body, binary) = match value {
            HostValue::String(s) => (s.into_string().map_err(|_| "encoding")?.into_bytes(), false),
            HostValue::Bytes(v) | HostValue::Buffer(v) => (v, true),
            HostValue::TypedArray(v) => (v.with_bytes(<[u8]>::to_vec), true),
            _ => return Err("expected string or binary body"),
        };
        if body.len() > self.request_limit
            || self
                .remaining
                .try_update(
                    std::sync::atomic::Ordering::Relaxed,
                    std::sync::atomic::Ordering::Relaxed,
                    |n| n.checked_sub(1),
                )
                .is_err()
        {
            return Err("limit");
        }
        let endpoint = &self.jobs["services"][id];
        let url = endpoint["url"].as_str().ok_or("service")?;
        let method = Method::from_bytes(endpoint["method"].as_str().unwrap_or("POST").as_bytes())
            .map_err(|_| "method")?;
        let _permit = SLOTS.acquire().await.map_err(|_| "busy")?;
        let mut request = CLIENT
            .as_ref()
            .ok_or("client")?
            .request(method.clone(), url)
            .timeout(Duration::from_millis(
                endpoint["timeout_ms"]
                    .as_u64()
                    .unwrap_or(5000)
                    .clamp(100, 15000),
            ));
        let connection = &self.connections[id];
        if endpoint["requiresConnection"] == true && connection["url"] != url {
            return Err("connection_missing");
        }
        if connection["url"] == url
            && let Some(headers) = connection["headers"].as_object()
        {
            for (name, value) in headers {
                request = request.header(name.as_str(), value.as_str().ok_or("header")?);
            }
        }
        request = if method == Method::GET {
            if binary || body.len() > 65536 {
                return Err("query");
            }
            request.query(&[("q", std::str::from_utf8(&body).map_err(|_| "encoding")?)])
        } else {
            let mime = content_type
                .or_else(|| endpoint["content_type"].as_str())
                .unwrap_or(if binary {
                    "application/octet-stream"
                } else {
                    "application/json"
                });
            request.header(CONTENT_TYPE, mime).body(body)
        };
        let response = request
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    "timeout"
                } else {
                    "transport"
                }
            })?
            .error_for_status()
            .map_err(|e| match e.status().map(|s| s.as_u16()) {
                Some(401 | 403) => "authorization_failed",
                Some(429) => "rate_limited",
                Some(500..=599) => "server_failed",
                _ => "http",
            })?;
        if !response.status().is_success() {
            return Err("http");
        }
        let status = response.status().as_u16();
        let chunks = stream::try_unfold(
            (response, 65536_usize, _permit),
            |(mut response, left, permit)| async move {
                let Some(bytes) = response
                    .chunk()
                    .await
                    .map_err(|e| if e.is_timeout() { "timeout" } else { "read" })?
                else {
                    return Ok(None);
                };
                let remaining = left.checked_sub(bytes.len()).ok_or("limit")?;
                Ok(Some((bytes.to_vec(), (response, remaining, permit))))
            },
        );
        Ok((status, Body(Some(chunks.boxed()))))
    }
    async fn run(
        self: Arc<Self>,
        request: &str,
        audio: Option<Audio>,
        progress: mpsc::SyncSender<String>,
    ) -> Response {
        let (id, body) = request.split_once('\n').ok_or("request")?;
        let Some(script) = self.jobs["scripts"][id].as_str() else {
            if audio.is_some() {
                return Err("audio requires a script");
            }
            let (_, Body(stream)) = self.send(id, body.into(), None).await?;
            let mut stream = stream.ok_or("read")?;
            let mut bytes = Vec::new();
            while let Some(chunk) = stream.next().await {
                bytes.extend(chunk?);
            }
            return String::from_utf8(bytes).map_err(|_| "encoding");
        };
        // Base64, a JSON envelope and the original typed view may coexist.
        // Scale only the recording VM, not the ordinary Rime and UI budgets.
        let n = audio.as_ref().map_or(0, |a| a.bytes.len() as u64);
        let audio = audio.map(Audio::into_script);
        let plugin = self.jobs["owner"].is_string();
        let calls = self.clone();
        let body = body.to_owned();
        let rt = Runtime::make()
            .limits(Limits {
                timeout_ms: Some(15000),
                max_output_bytes: Some(65536),
                max_result_bytes: Some(65536),
                max_heap_bytes: Some((8 << 20) + 12 * n),
                max_steps: Some(1_000_000 + 8 * n),
                ..Default::default()
            })
            .globals(move |_| {
                let calls = calls.clone();
                let progress = progress.clone();
                let files = calls.clone();
                let resource = HostFunction::new_async(move |args, _| {
                    let files = files.clone();
                    async move {
                        let id = args
                            .first()
                            .and_then(HostValue::as_str)
                            .ok_or_else(|| HostValue::from("resource id"))?;
                        let entry = files.jobs["resources"][id].clone();
                        let home = files.home.clone();
                        let data = tokio::task::spawn_blocking(move || {
                            resources::read(&home, &entry, 4 << 20)
                        })
                        .await
                        .map_err(|_| HostValue::from("resource_read"))?
                        .inspect_err(|e| *files.failure.lock().unwrap() = Some(*e))
                        .map_err(HostValue::from)?;
                        Ok(HostValue::TypedArray(
                            TypedArray::new(TypedKind::U8, data).unwrap(),
                        ))
                    }
                });
                let engine = calls.clone();
                let http = HostFunction::new_async(move |args, _| {
                    let calls = calls.clone();
                    async move {
                        let mut args = args.into_iter();
                        let service = args.next().ok_or_else(|| HostValue::from("service"))?;
                        let id = service.as_str().ok_or_else(|| HostValue::from("service"))?;
                        let data = args.next().ok_or_else(|| HostValue::from("body"))?;
                        let mime = args.next();
                        let content_type = mime
                            .as_ref()
                            .map(|v| v.as_str().ok_or_else(|| HostValue::from("content type")))
                            .transpose()?;
                        let (status, body) = calls
                            .send(id, data, content_type)
                            .await
                            .inspect_err(|e| *calls.failure.lock().unwrap() = Some(*e))
                            .map_err(HostValue::from)?;
                        Ok(HostValue::Response(StreamingResponse::new(
                            status,
                            Some(Box::new(body)),
                        )))
                    }
                });
                let preview = HostFunction::new(move |args, _| {
                    if let Some(value) = args.first().and_then(HostValue::as_str) {
                        let _ = progress.try_send(value.chars().take(512).collect());
                    }
                    HostValue::from(true)
                });
                let mut globals = vec![
                    ("input", HostValue::from(body.clone())),
                    ("http", HostValue::from(http)),
                    ("preview", HostValue::from(preview)),
                ];
                if plugin {
                    globals.push(("resource", HostValue::from(resource)));
                    if let Some(w) = &engine.workers {
                        globals.push((
                            "__inkflow",
                            w.api(engine.home.clone(), engine.jobs.clone(), engine.clone()),
                        ));
                    }
                }
                if let Some(data) = &audio {
                    globals.push(("audio", data.clone()));
                }
                globals
            });
        let outcome = rt
            .execute_async(script, &Default::default())
            .await
            .map_err(|_| self.failure.lock().unwrap().unwrap_or("interrupted"))?;
        let value = outcome
            .json()
            .map_err(|_| self.failure.lock().unwrap().unwrap_or("script"))?;
        Ok(if let Value::String(s) = value {
            s
        } else {
            value.to_string()
        })
    }
}

pub struct Pending {
    task: Option<JoinHandle<()>>,
    pub request: String,
    result: mpsc::Receiver<Response>,
    pub progress: mpsc::Receiver<String>,
}
fn routes(work: &std::path::Path) -> Value {
    std::fs::read_to_string(work.join("input.conf"))
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| serde_json::from_str(line.strip_prefix("rime_routes=")?).ok())
        })
        .unwrap_or_default()
}
pub fn active_project(work: &std::path::Path) -> Value {
    let catalog = routes(work);
    let id = catalog["active"].as_str().unwrap_or_default();
    serde_json::json!({"project":id,"program":catalog["items"][id]["version"]})
}

enum Source {
    Session(Arc<Value>),
    Plugin(Arc<Value>, Option<Audio>, Option<native::Workers>),
    Project { id: String, version: String },
}
impl Pending {
    pub fn failed(reason: &'static str) -> Self {
        let (tx, result) = mpsc::channel();
        let _ = tx.send(Err(reason));
        Self {
            task: None,
            result,
            request: String::new(),
            progress: mpsc::channel().1,
        }
    }
    pub fn start(jobs: Arc<Value>, work: PathBuf, request: String) -> Self {
        Self::spawn(Source::Session(jobs), work, request, None)
    }
    pub fn plugin(
        jobs: Arc<Value>,
        work: PathBuf,
        request: String,
        audio: Option<Audio>,
        workers: Option<native::Workers>,
    ) -> Self {
        Self::spawn(Source::Plugin(jobs, audio, workers), work, request, None)
    }
    pub fn view(
        jobs: Option<Arc<Value>>,
        id: &str,
        version: &str,
        work: PathBuf,
        request: String,
        wake: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Self {
        let source = match jobs {
            Some(jobs) => Source::Plugin(jobs, None, None),
            None => Source::Project {
                id: id.into(),
                version: version.into(),
            },
        };
        Self::spawn(source, work, request, wake)
    }
    fn spawn(
        source: Source,
        work: PathBuf,
        request: String,
        wake: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Self {
        let (tx, result) = mpsc::channel();
        let (progress_tx, progress) = mpsc::sync_channel(2);
        // Wake the view after the result sender is closed, including early
        // returns, runtime unavailability and cancellation.
        struct Notify(Option<Arc<dyn Fn() + Send + Sync>>);
        impl Drop for Notify {
            fn drop(&mut self) {
                if let Some(wake) = self.0.take() {
                    wake();
                }
            }
        }
        let notify = Notify(wake);
        let task = POOL.as_ref().map(|pool| {
            let request = request.clone();
            pool.spawn(async move {
                let _notify = notify;
                let tx = tx;
                let mut audio = None;
                let mut workers = None;
                let jobs = match source {
                    Source::Plugin(jobs, bytes, w) => {
                        workers = w;
                        audio = bytes;
                        jobs
                    }
                    Source::Session(jobs) => {
                        sleep(Duration::from_millis(100)).await;
                        jobs
                    }
                    Source::Project { id, version } => {
                        // Resolve off the frame loop. Never put service definitions in the UI protocol.
                        let routes = routes(&work);
                        let item = &routes["items"][&id];
                        if item["version"] != version {
                            let _ = tx.send(Err("project changed"));
                            return;
                        }
                        Arc::new(item["jobs"].clone())
                    }
                };
                let mut connections = connections(&work);
                if let Some(owner) = jobs["owner"].as_str() {
                    connections = connections["plugins"][owner].clone();
                }
                let calls = Arc::new(Calls {
                    workers,
                    failure: Default::default(),
                    home: resources::home(&work),
                    jobs,
                    connections,
                    remaining: 8.into(),
                    request_limit: if audio.is_some() { 64 << 20 } else { 65536 },
                });
                let r = timeout(
                    Duration::from_secs(15),
                    calls.run(&request, audio, progress_tx),
                )
                .await
                .unwrap_or(Err("timeout"));
                let _ = tx.send(r.and_then(|text| {
                    if text.len() <= 56000 && !text.contains('\0') {
                        Ok(text)
                    } else {
                        Err("limit")
                    }
                }));
            })
        });
        Self {
            task,
            result,
            progress,
            request,
        }
    }
    pub fn take(&self) -> Option<Response> {
        match self.result.try_recv() {
            Ok(text) => Some(text),
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("runtime")),
            Err(mpsc::TryRecvError::Empty) => None,
        }
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort()
        }
    }
}
