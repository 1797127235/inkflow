//! The native worker owns librime's global state. A session never crosses a worker restart.
use std::{
    cell::RefCell,
    io::{self, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    rc::{Rc, Weak},
};
use tempfile::TempDir;

#[derive(Default)]
pub struct Frame {
    pub handled: bool,
    pub commit: Option<String>,
    pub raw: String,
    pub caret: usize,
    pub display: String,
    pub cursor: usize,
    pub selection: [usize; 2],
    pub preview: String,
    pub select_keys: String,
    pub select_labels: Vec<String>,
    pub highlighted: u32,
    pub offset: u32,
    pub size: u32,
    pub has_next: bool,
    pub status: String,
    pub buttons: Vec<(String, String)>,
    pub request: String,
    pub words: Vec<(String, String, &'static str)>,
}

pub enum Action {
    Key(u32, u32),
    Select(u32),
    Clear,
    Caret(u32),
    AsciiPunct(bool),
    Highlight(u32),
    Page(bool),
    Delete(u32),
    Commit,
    Tool(u32),
    Result(String),
    Dispatch(String),
}

struct Worker {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    next: u32,
    program: String,
    learning_id: String,
    _temp: Option<TempDir>,
    stage: TempDir,
    base: std::path::PathBuf,
    count: u32,
    entries: Rc<crate::config::PackIndex>,
    vocabulary: Rc<std::collections::BTreeMap<String, String>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.input.take();
        let _ = self.child.wait();
    }
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

impl Worker {
    fn matches(&self, opt: &crate::config::Options) -> bool {
        self.program == opt.program
            && self.learning_id == opt.learning_id
            && self.count == opt.count
            && self.entries == opt.packs
            && self.vocabulary == opt.vocabulary
    }
    fn stage_schema(&self, schema: &str) -> io::Result<()> {
        let file = format!("{schema}.schema.yaml");
        let dest = self.stage.path().join(&file);
        if !dest.try_exists()? {
            let mut doc: serde_json::Value =
                serde_json::from_slice(&std::fs::read(self.base.join(&file))?)?;
            doc["menu"]["page_size"] = serde_json::json!(self.count);
            let mut out = tempfile::NamedTempFile::new_in(self.stage.path())?;
            serde_json::to_writer(&mut out, &doc)?;
            out.persist_noclobber(dest).map_err(|e| e.error)?;
        }
        Ok(())
    }
    fn start(
        resources: &Path,
        work: &Path,
        personal: Option<&Path>,
        opt: &crate::config::Options,
    ) -> io::Result<Self> {
        let program = opt.program.as_str();
        let learning_id = opt.learning_id.as_str();
        let root = resources.join("rime");
        let temp = personal.is_none().then(tempfile::tempdir).transpose()?;
        let profile = match personal {
            Some(path) => {
                let dir = if program.is_empty() {
                    path.join("rime")
                } else {
                    path.join("rime-learning").join(learning_id)
                };
                std::fs::create_dir_all(&dir)?;
                dir
            }
            None => temp.as_ref().unwrap().path().to_owned(),
        };
        let stage = if program.is_empty() {
            root.join("data/build")
        } else {
            let dir = work
                .with_file_name(if cfg!(windows) {
                    "studio"
                } else {
                    "inkflow-studio"
                })
                .join("rime")
                .join(program);
            // Keep only a fixed bootstrap in the learning directory. Each
            // worker loads its own immutable revision, including during undo.
            let source = b"assert(loadfile(assert(os.getenv('INKFLOW_RIME_LOADER')), 't'))()\n";
            let loader = profile.join("rime.lua");
            if loader.try_exists()? {
                if std::fs::read(&loader)?.as_slice() != source {
                    return Err(invalid());
                }
            } else {
                let mut file = tempfile::NamedTempFile::new_in(&profile)?;
                file.write_all(source)?;
                file.persist_noclobber(&loader).map_err(|e| e.error)?;
            }
            dir.join("out")
        };
        // Only session-specific schema settings go into staging. Rime resolves
        // installed dictionaries from its prebuilt directory.
        let runtime = tempfile::tempdir()?;
        if !program.is_empty() {
            for file in std::fs::read_dir(&stage)? {
                let file = file?;
                if file.path().extension().is_some_and(|ext| ext == "bin") {
                    let dest = runtime.path().join(file.file_name());
                    if std::fs::hard_link(file.path(), &dest).is_err() {
                        std::fs::copy(file.path(), dest)?;
                    }
                }
            }
        }
        let mut entries =
            io::BufWriter::new(std::fs::File::create(runtime.path().join("entries"))?);
        for (key, word) in opt.vocabulary.iter() {
            writeln!(entries, "0\t{key}\t{word}")?;
        }
        for (source, key, word) in &opt.packs.rows {
            writeln!(entries, "{source}\t{key}\t{word}")?;
        }
        entries.flush()?;
        drop(entries);
        let bin = root
            .join("bin/inkflow-rime")
            .with_extension(std::env::consts::EXE_EXTENSION);
        let mut cmd = Command::new(bin);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        if !program.is_empty() {
            let script = stage.with_file_name("rime.lua");
            std::fs::File::open(&script)?;
            cmd.env("INKFLOW_RIME_LOADER", std::path::absolute(script)?);
        }
        let mut child = cmd
            .current_dir(root.join("data"))
            .arg("--serve")
            .arg(std::path::absolute(profile)?)
            .arg(runtime.path())
            .env("INKFLOW_ENTRIES", runtime.path().join("entries"))
            .args((!program.is_empty()).then_some("personal"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let input = child.stdin.take();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut worker = Self {
            child,
            input,
            output,
            next: 0,
            program: program.to_owned(),
            learning_id: learning_id.to_owned(),
            _temp: temp,
            stage: runtime,
            base: stage,
            count: opt.count,
            entries: opt.packs.clone(),
            vocabulary: opt.vocabulary.clone(),
        };
        match worker.number()? {
            op::READY => Ok(worker),
            op::PROFILE_BUSY if personal.is_some() => Err(io::ErrorKind::WouldBlock.into()),
            _ => Err(invalid()),
        }
    }
    fn number(&mut self) -> io::Result<u32> {
        let mut buf = [0; 4];
        self.output.read_exact(&mut buf)?;
        Ok(u32::from_le_bytes(buf))
    }
    fn field(&mut self) -> io::Result<String> {
        let n = self.number()? as usize;
        if n > op::MAX_FIELD_BYTES as usize {
            return Err(invalid());
        }
        let mut data = vec![0; n];
        self.output.read_exact(&mut data)?;
        String::from_utf8(data).map_err(|_| invalid())
    }
    fn ack(&mut self) -> io::Result<()> {
        if self.number()? != op::READY {
            return Err(invalid());
        }
        Ok(())
    }
    fn send(&mut self, request: [u32; op::REQUEST_WORDS as usize]) -> io::Result<()> {
        let mut bytes = [0; op::REQUEST_WORDS as usize * 4];
        for (chunk, value) in bytes.chunks_exact_mut(4).zip(request) {
            chunk.copy_from_slice(&value.to_le_bytes());
        }
        self.input.as_mut().ok_or_else(invalid)?.write_all(&bytes)
    }
    fn frame(&mut self) -> io::Result<Frame> {
        let handled = self.number()? != 0;
        let commit = self.field()?;
        let raw = self.field()?;
        let caret = self.number()? as usize;
        let display = self.field()?;
        let cursor = self.number()? as usize;
        if !raw.is_char_boundary(caret) || !display.is_char_boundary(cursor) {
            return Err(invalid());
        }
        let selection = [self.number()? as usize, self.number()? as usize];
        if selection[0] > selection[1] || !selection.iter().all(|&i| display.is_char_boundary(i)) {
            return Err(invalid());
        }
        let preview = self.field()?;
        let size = self.number()?;
        let offset = self.number()?.checked_mul(size).ok_or_else(invalid)?;
        let last = self.number()? != 0;
        let highlighted = self.number()?;
        let select_keys = self.field()?;
        let count = self.number()?;
        if count > size
            || size > crate::session::MAX_CANDIDATES as u32
            || highlighted >= count.max(1)
        {
            return Err(invalid());
        }
        let mut words = Vec::with_capacity(count as usize);
        let mut select_labels = Vec::with_capacity(count as usize);
        for _ in 0..count {
            select_labels.push(self.field()?);
            let text = self.field()?;
            let note = self.field()?;
            let (note, source) = match note.as_str() {
                "\u{1f}phrase" => (String::new(), "phrase"),
                "\u{1f}pack" => (String::new(), "pack"),
                _ => (note, "rime"),
            };
            words.push((text, note, source));
        }
        let buttons = self
            .field()?
            .lines()
            .filter_map(|s| s.split_once('\t'))
            .map(|(id, label)| (id.to_owned(), label.to_owned()))
            .collect();
        let status = self.field()?.chars().take(512).collect();
        let request = self.field()?;
        Ok(Frame {
            handled,
            commit: (!commit.is_empty()).then_some(commit),
            raw,
            caret,
            display,
            cursor,
            selection,
            preview,
            select_labels,
            select_keys,
            highlighted,
            offset,
            size,
            has_next: !last && count > 0,
            buttons,
            status,
            request,
            words,
        })
    }
}

#[derive(Default)]
pub struct Pool(RefCell<Option<Rc<RefCell<Worker>>>>);
impl Pool {
    // Unfinished compositions own their worker. New compositions use the
    // requested version without a writer until the previous one drains.
    pub fn draining(&self, opt: &crate::config::Options) -> bool {
        self.0.borrow().as_ref().is_some_and(|current| {
            let worker = current.borrow();
            !worker.matches(opt)
                && worker.learning_id == opt.learning_id
                && Rc::strong_count(current) > 1
        })
    }

    pub fn open(
        &self,
        resources: &Path,
        work: &Path,
        profile: Option<&Path>,
        opt: &crate::config::Options,
    ) -> io::Result<Context> {
        let mut pool = self.0.borrow_mut();
        if let Some(current) = pool.as_ref() {
            let mut worker = current.borrow_mut();
            let exited = worker.child.try_wait()?.is_some();
            if exited || !worker.matches(opt) {
                drop(worker);
                pool.take();
            }
        }
        if pool.is_none() {
            *pool = Some(Rc::new(RefCell::new(Worker::start(
                resources, work, profile, opt,
            )?)));
        }
        let worker = pool.as_ref().unwrap().clone();
        let base = if opt.program.is_empty() {
            crate::schemes::find(&opt.scheme)
                .and_then(|s| s["schema"].as_str())
                .ok_or_else(invalid)?
        } else {
            crate::schemes::PERSONAL
        };
        let schema =
            crate::schemes::schema_id(base, opt.mixed, profile.is_some()).ok_or_else(invalid)?;
        if schema.is_empty() || schema.len() > op::MAX_SCHEMA_BYTES as usize {
            return Err(invalid());
        }
        let mut w = worker.borrow_mut();
        let id = w.next.checked_add(1).ok_or_else(invalid)?;
        w.next = id;
        w.stage_schema(&schema)?;
        let flags = u32::from(!opt.chinese)
            | (u32::from(!opt.custom_output) << 1)
            | (u32::from(opt.traditional) << 2)
            | (u32::from(opt.use_entries && opt.inline) << 3);
        w.send([id, op::OPEN, schema.len() as u32, flags, opt.sources])?;
        w.input
            .as_mut()
            .ok_or_else(invalid)?
            .write_all(schema.as_bytes())?;
        w.ack()?;
        drop(w);
        Ok(Context {
            worker: Rc::downgrade(&worker),
            composing: None,
            id,
        })
    }
}

pub struct Context {
    worker: Weak<RefCell<Worker>>,
    composing: Option<Rc<RefCell<Worker>>>,
    id: u32,
}
impl Drop for Context {
    fn drop(&mut self) {
        let Some(worker) = self.worker.upgrade() else {
            return;
        };
        let mut w = worker.borrow_mut();
        if w.send([self.id, op::CLOSE, 0, 0, 0]).is_ok() {
            let _ = w.ack();
        }
    }
}
impl Context {
    pub fn is_open(&self) -> bool {
        self.worker.strong_count() != 0
    }

    pub fn run(&mut self, action: Action) -> io::Result<Frame> {
        let mut body = String::new();
        let (op, arg, flags) = match action {
            Action::Dispatch(value) => {
                body = value;
                (op::DISPATCH, body.len() as u32, 0)
            }
            Action::Result(value) => {
                body = value;
                (op::RESULT, body.len() as u32, 0)
            }
            Action::Key(code, modifiers) => (op::KEY, code, modifiers),
            Action::Select(index) => (op::SELECT, index, 0),
            Action::Clear => (op::CLEAR, 0, 0),
            Action::Caret(pos) => (op::CARET, pos, 0),
            Action::AsciiPunct(value) => (op::ASCII_PUNCT, value as u32, 0),
            Action::Highlight(index) => (op::HIGHLIGHT, index, 0),
            Action::Page(back) => (op::PAGE, back as u32, 0),
            Action::Delete(index) => (op::DELETE, index, 0),
            Action::Commit => (op::COMMIT, 0, 0),
            Action::Tool(action) => (op::TOOL, action, 0),
        };
        let worker = self.worker.upgrade().ok_or(io::ErrorKind::BrokenPipe)?;
        let frame = {
            let mut w = worker.borrow_mut();
            w.send([self.id, op, arg, flags, 0])?;
            if !body.is_empty() {
                w.input
                    .as_mut()
                    .ok_or_else(invalid)?
                    .write_all(body.as_bytes())?;
            }
            w.frame()?
        };
        self.composing = (!frame.raw.is_empty()).then_some(worker);
        Ok(frame)
    }
}

pub(crate) mod op {
    include!("../../bindings/generated/rime.rs");
}
