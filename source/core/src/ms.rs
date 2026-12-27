//! Narrow adapter to msime-engine-capi v0.1.2 (ABI 1.1).
//! See crates/engine-capi/include/msime_engine.h at upstream 9677977c.
//! All borrowed strings are copied before the next mutation of the session.
use serde_json::{Value, json};
use std::{
    ffi::{CStr, c_char, c_void},
    mem::size_of,
    path::Path,
    ptr,
};
type Handle = *mut c_void;
#[repr(C)]
#[derive(Default, Copy, Clone)]
struct Slice {
    ptr: *const u8,
    len: usize,
}
impl Slice {
    fn from_str(s: &str) -> Self {
        Self {
            ptr: s.as_ptr(),
            len: s.len(),
        }
    }
    // Only for live slices returned by the pinned C library.
    fn owned(self) -> String {
        if self.len == 0 || self.ptr.is_null() {
            return String::new();
        }
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(self.ptr, self.len) })
            .into_owned()
    }
}
#[repr(C)]
struct Paths {
    size: u32,
    resources: Slice,
    data: Slice,
    cache: Slice,
    dict: Slice,
}
#[repr(C)]
#[derive(Default)]
struct Response {
    size: u32,
    handled: u32,
    has_commit: u32,
    diagnostic: u32,
    rev: u64,
    commit: Slice,
    message: Slice,
}
#[repr(C)]
#[derive(Default)]
struct Snapshot {
    size: u32,
    scheme: u32,
    rev: u64,
    count: u32,
    flags: u32,
    mode: u32,
    caret: u32,
    start: u32,
    end: u32,
    preedit: Slice,
    edit: Slice,
    conversion: Slice,
    symbols: Slice,
}
#[repr(C)]
#[derive(Default)]
struct Candidate {
    size: u32,
    index: u32,
    source: u32,
    scheme: u32,
    flags: u32,
    fixed: i32,
    word: Slice,
    code: Slice,
    note: Slice,
    corrected: Slice,
}

unsafe extern "C" {
    fn msime_engine_abi_version() -> u32;
    fn msime_engine_prepare_runtime(
        p: *const Paths,
        id: *const u8,
        n: usize,
        out: *mut *mut c_char,
    ) -> i32;
    fn msime_engine_string_free(s: *mut c_char);
    fn msime_engine_session_new(json: *const u8, len: usize, out: *mut Handle) -> i32;
    fn msime_engine_session_free(s: Handle) -> i32;
    fn msime_engine_reset_context(s: Handle) -> i32;
    fn msime_engine_key_char(s: Handle, ch: u8, flags: u32, r: *mut Response) -> i32;
    fn msime_engine_key_punct(s: Handle, ch: u8, r: *mut Response) -> i32;
    fn msime_engine_command(s: Handle, cmd: u32, r: *mut Response) -> i32;
    fn msime_engine_select(s: Handle, rev: u64, index: u32, r: *mut Response) -> i32;
    fn msime_engine_finish(s: Handle, rev: u64, index: u32, r: *mut Response) -> i32;
    fn msime_engine_expand_candidates(s: Handle, grew: *mut u32) -> i32;
    fn msime_engine_state_get(s: Handle, v: *mut Snapshot) -> i32;
    fn msime_engine_candidate_get(s: Handle, rev: u64, index: u32, c: *mut Candidate) -> i32;
    fn msime_engine_flush_learning(flags: u32) -> i32;
}
pub fn shutdown() -> i32 {
    unsafe { msime_engine_flush_learning(1) }
}
pub type Result<T> = std::result::Result<T, i32>;
fn check(rc: i32) -> Result<()> {
    if rc == 0 { Ok(()) } else { Err(rc) }
}
pub fn prepare(resources: &Path, work: &Path) -> Result<Value> {
    let version = unsafe { msime_engine_abi_version() };
    if version >> 16 != 1 || version & 65535 < 1 {
        return Err(4);
    }
    let data = work.join("state");
    let cache = work.join("cache");
    for dir in [work, &data, &cache] {
        if !dir.is_absolute() || dir.is_symlink() {
            return Err(3);
        }
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(dir).map_err(|_| 3)?;
    }
    let resources = resources.to_str().ok_or(1)?;
    let data = data.to_str().ok_or(1)?;
    let cache = cache.to_str().ok_or(1)?;
    let p = Paths {
        size: size_of::<Paths>() as u32,
        resources: Slice::from_str(resources),
        data: Slice::from_str(data),
        cache: Slice::from_str(cache),
        dict: Slice::default(),
    };
    let id = b"quanpin-2_0_41";
    let mut out = ptr::null_mut();
    unsafe {
        check(msime_engine_prepare_runtime(
            &p,
            id.as_ptr(),
            id.len(),
            &mut out,
        ))?;
        if out.is_null() {
            return Err(2);
        }
        let dictionaries = CStr::from_ptr(out).to_string_lossy().into_owned();
        msime_engine_string_free(out);
        Ok(
            json!({"resources":resources,"user_data":data,"cache":cache,"dictionaries":dictionaries}),
        )
    }
}
#[derive(Default)]
pub struct View {
    pub rev: u64,
    pub total: u32,
    pub flags: u32,
    pub mode: u32,
    pub caret: u32,
    pub start: u32,
    pub end: u32,
    pub shown: String,
    pub raw: String,
    pub conversion: String,
    pub symbols: String,
}
#[derive(Clone, Default)]
pub struct Row {
    pub word: String,
    pub source: u32,
    pub flags: u32,
    pub code: String,
    pub corrected: String,
}
#[derive(Default)]
pub struct Effect {
    pub handled: bool,
    pub text: String,
    pub diagnostic: u32,
    pub rev: u64,
}
pub enum Action {
    Char(u8, bool),
    Punct(u8),
    Command(u32),
    Pick(u64, u32),
    Finish(u64, u32),
}
pub const BACK: u32 = 0;
pub const COMMIT: u32 = 2;
pub const CANCEL: u32 = 3;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 5;
pub const HOME: u32 = 6;
pub const END: u32 = 7;
pub const DELETE: u32 = 8;
pub const CONVERT_LEFT: u32 = 12;
pub const CONVERT_RIGHT: u32 = 13;
pub const RAW_NO_LEARN: u32 = 14;
pub const ENGLISH: u32 = 4;
pub const ANSWERS: u32 = 2;
pub const SENTENCE: u32 = 4;
pub const FUZZY: u32 = 1;
pub const PREDICTION: u32 = 1;
pub const SEPARATOR: u32 = 8;
pub struct Engine(Handle);
impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            msime_engine_session_free(self.0);
        }
    }
}
impl Engine {
    pub fn new(cfg: &Value) -> Result<Self> {
        let data = cfg.to_string();
        let mut s = ptr::null_mut();
        check(unsafe { msime_engine_session_new(data.as_ptr(), data.len(), &mut s) })?;
        if s.is_null() {
            return Err(2);
        }
        Ok(Self(s))
    }
    pub fn send(&mut self, a: Action) -> Result<Effect> {
        let mut r = Response {
            size: size_of::<Response>() as u32,
            ..Default::default()
        };
        check(unsafe {
            match a {
                Action::Char(ch, shift) => msime_engine_key_char(self.0, ch, shift as u32, &mut r),
                Action::Punct(ch) => msime_engine_key_punct(self.0, ch, &mut r),
                Action::Command(cmd) => msime_engine_command(self.0, cmd, &mut r),
                Action::Pick(rev, i) => msime_engine_select(self.0, rev, i, &mut r),
                Action::Finish(rev, i) => msime_engine_finish(self.0, rev, i, &mut r),
            }
        })?;
        Ok(Effect {
            handled: r.handled != 0,
            text: if r.has_commit != 0 {
                r.commit.owned()
            } else {
                String::new()
            },
            diagnostic: r.diagnostic,
            rev: r.rev,
        })
    }
    pub fn reset(&mut self) -> Result<()> {
        // Escape leaves conversion first. A second cancel discards its spelling.
        for _ in 0..2 {
            self.send(Action::Command(CANCEL))?;
            if self.view()?.raw.is_empty() {
                break;
            }
        }
        check(unsafe { msime_engine_reset_context(self.0) })?;
        if !self.view()?.raw.is_empty() {
            return Err(2);
        }
        Ok(())
    }
    pub fn expand(&mut self) -> Result<()> {
        let mut grew = 0;
        check(unsafe { msime_engine_expand_candidates(self.0, &mut grew) })
    }
    pub fn view(&self) -> Result<View> {
        let mut v = Snapshot {
            size: size_of::<Snapshot>() as u32,
            ..Default::default()
        };
        check(unsafe { msime_engine_state_get(self.0, &mut v) })?;
        Ok(View {
            rev: v.rev,
            total: v.count,
            flags: v.flags,
            mode: v.mode,
            caret: v.caret,
            start: v.start,
            end: v.end,
            shown: v.preedit.owned(),
            raw: v.edit.owned(),
            conversion: v.conversion.owned(),
            symbols: v.symbols.owned(),
        })
    }
    pub fn row(&self, rev: u64, i: u32) -> Result<Row> {
        let mut c = Candidate {
            size: size_of::<Candidate>() as u32,
            ..Default::default()
        };
        check(unsafe { msime_engine_candidate_get(self.0, rev, i, &mut c) })?;
        Ok(Row {
            word: c.word.owned(),
            source: c.source,
            flags: c.flags,
            code: c.code.owned(),
            corrected: c.corrected.owned(),
        })
    }
}
