//! C ABI for native frontends. Safety contract in input.h: handles are owned, single-threaded.
//! The host copies a frame before invoking any reentrant UI calls.
use crate::{
    config::Runtime,
    session::{MAX_CANDIDATES, Session},
};
use std::{
    ffi::{CStr, c_char},
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    ptr,
    rc::Rc,
};

#[repr(C)]
pub struct Frame {
    token: u64,
    handled: u32,
    caret: u32,
    focus_end: u32,
    offset: u32,
    selected: u32,
    size: u32,
    count: u32,
    commit: *const c_char,
    raw: *const c_char,
    display: *const c_char,
    words: [*const c_char; MAX_CANDIDATES],
    actions: [u32; MAX_CANDIDATES],
    chinese: u32,
    url: u32,
    tool: u32,
    has_next: u32,
    pending: u32,
    button_count: u32,
    closing: *const c_char,
    panel: *const c_char,
    status: *const c_char,
    annotations: [*const c_char; MAX_CANDIDATES],
}
pub struct Handle {
    session: Session,
    strings: [Vec<u8>; 5 + MAX_CANDIDATES * 2],
}
unsafe fn path(p: *const c_char) -> Option<PathBuf> {
    if p.is_null() {
        return None;
    }
    let path = PathBuf::from(unsafe { CStr::from_ptr(p) }.to_str().ok()?);
    path.is_absolute().then_some(path)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_runtime_new(
    resources: *const c_char,
    work: *const c_char,
    profile: *const c_char,
) -> *mut Rc<Runtime> {
    catch_unwind(|| unsafe {
        let user = if profile.is_null() {
            None
        } else {
            Some(path(profile)?)
        };
        let rt = Runtime::new(path(resources)?, path(work)?, user).ok()?;
        Some(Box::into_raw(Box::new(Rc::new(rt))))
    })
    .ok()
    .flatten()
    .unwrap_or(ptr::null_mut())
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_prepare(rt: *const Rc<Runtime>, personal_allowed: u32) {
    if let Some(rt) = unsafe { rt.as_ref() } {
        let _ = catch_unwind(AssertUnwindSafe(|| rt.prepare(personal_allowed != 0)));
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_session_new(rt: *const Rc<Runtime>, page_limit: u32) -> *mut Handle {
    if rt.is_null() {
        return ptr::null_mut();
    }
    let mut session = Session::new(unsafe { (*rt).clone() });
    session.page_limit = page_limit.clamp(9, MAX_CANDIDATES as u32);
    Box::into_raw(Box::new(Handle {
        session,
        strings: std::array::from_fn(|_| Vec::new()),
    }))
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_session_free(s: *mut Handle) {
    if !s.is_null() {
        unsafe { ink_blur(s) };
        drop(unsafe { Box::from_raw(s) })
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_runtime_free(rt: *mut Rc<Runtime>) {
    if !rt.is_null() {
        drop(unsafe { Box::from_raw(rt) })
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_focus(s: *mut Handle, app: *const c_char, bytes: u32) {
    let Some(s) = (unsafe { s.as_mut() }) else {
        return;
    };
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let id = if app.is_null() || bytes > 128 {
            ""
        } else {
            let raw = unsafe { std::slice::from_raw_parts(app.cast::<u8>(), bytes as usize) };
            std::str::from_utf8(raw).unwrap_or_default()
        };
        s.session.focus(id);
    }));
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_blur(s: *mut Handle) {
    if let Some(h) = unsafe { s.as_mut() } {
        let _ = catch_unwind(AssertUnwindSafe(|| h.session.blur()));
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_idle(s: *mut Handle) {
    if let Some(h) = unsafe { s.as_mut() } {
        let _ = catch_unwind(AssertUnwindSafe(|| h.session.idle()));
        h.strings = std::array::from_fn(|_| Vec::new());
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_personal_active(s: *const Handle) -> u32 {
    unsafe { s.as_ref() }.is_some_and(|h| h.session.personal_active()) as u32
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_private(s: *mut Handle, enabled: u32) {
    if let Some(h) = unsafe { s.as_mut() } {
        let _ = catch_unwind(AssertUnwindSafe(|| h.session.set_private(enabled != 0)));
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_pair_closed(s: *mut Handle, opening: u32) {
    if let Some(h) = unsafe { s.as_mut() } {
        let _ = catch_unwind(AssertUnwindSafe(|| h.session.paired(opening as u8)));
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_clear(s: *mut Handle) {
    if let Some(h) = unsafe { s.as_mut() } {
        let _ = catch_unwind(AssertUnwindSafe(|| h.session.clear()));
        h.strings = std::array::from_fn(|_| Vec::new())
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_text_press(s: *const Handle, kind: u32) {
    use crate::events::Event;
    let event = match kind {
        0 => Event::Typing,
        1 => Event::Delete,
        2 => Event::Enter,
        _ => return,
    };
    if let Some(h) = unsafe { s.as_ref() } {
        let _ = catch_unwind(AssertUnwindSafe(|| h.session.text_press(event)));
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_language_changed(s: *const Handle, chinese: u32) {
    if let Some(h) = unsafe { s.as_ref() } {
        let _ = catch_unwind(AssertUnwindSafe(|| h.session.language_changed(chinese != 0)));
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_live_key(
    s: *mut Handle,
    key: u32,
    shift: u32,
    token: u64,
    row: u32,
    out: *mut Frame,
) -> i32 {
    unsafe { process(s, key, shift, token, row, out, true, None) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_key(
    s: *mut Handle,
    key: u32,
    shift: u32,
    token: u64,
    row: u32,
    out: *mut Frame,
) -> i32 {
    unsafe { process(s, key, shift, token, row, out, false, None) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_ui_command(
    s: *mut Handle,
    token: u64,
    data: *const u8,
    len: usize,
    out: *mut Frame,
) -> i32 {
    if data.is_null() || len == 0 || len > crate::session::COMMAND_BYTES {
        return 5;
    }
    let Ok(text) = std::str::from_utf8(unsafe { std::slice::from_raw_parts(data, len) }) else {
        return 5;
    };
    unsafe { process(s, crate::session::UI, 0, token, 0, out, true, Some(text)) }
}
unsafe fn process(
    s: *mut Handle,
    key: u32,
    shift: u32,
    token: u64,
    row: u32,
    out: *mut Frame,
    live: bool,
    command: Option<&str>,
) -> i32 {
    if s.is_null() || out.is_null() {
        return 8;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &mut *s };
        let dispatch = if live {
            Session::live_key
        } else {
            Session::key
        };
        let result = match command {
            Some(command) => h.session.ui_command(token, command),
            None => dispatch(&mut h.session, key, shift != 0, token, row),
        };
        let r = match result {
            Ok(r) => r,
            Err(e) => return e,
        };
        let p = &h.session.page;
        let strings = &mut h.strings;
        let mut save = |idx: usize, text: &str| {
            let buf = &mut strings[idx];
            buf.clear();
            if !text.as_bytes().contains(&0) {
                buf.extend_from_slice(text.as_bytes());
            }
            buf.push(0);
            buf.as_ptr().cast()
        };
        let mut words = [ptr::null(); MAX_CANDIDATES];
        for (i, w) in p.words.iter().enumerate() {
            words[i] = save(3 + i, w)
        }
        let mut annotations = [ptr::null(); MAX_CANDIDATES];
        for (i, value) in p.annotations.iter().enumerate() {
            annotations[i] = save(3 + MAX_CANDIDATES + i, value);
        }
        let panel = if p.words.is_empty() {
            String::new()
        } else {
            serde_json::json!([p.details, p.words, p.annotations]).to_string()
        };
        unsafe {
            *out = Frame {
                panel: save(3 + MAX_CANDIDATES * 2, &panel),
                annotations,
                status: save(4 + MAX_CANDIDATES * 2, p.status()),
                button_count: p.button_count() as u32,
                token: p.token,
                handled: r.handled as u32,
                caret: p.caret as u32,
                focus_end: p.focus_end as u32,
                offset: p.offset,
                selected: p.selected,
                size: p.size,
                count: p.words.len() as u32,
                commit: save(0, r.commit.as_deref().unwrap_or_default()),
                raw: save(1, &p.raw),
                display: save(2, &p.display),
                words,
                actions: p.actions,
                chinese: p.chinese as u32,
                url: p.url as u32,
                tool: p.tool,
                has_next: p.has_next as u32,
                pending: p.pending as u32,
                closing: h.session.closing(key, &r).unwrap_or(c"").as_ptr(),
            }
        };
        0
    }))
    .unwrap_or(7)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_committed(s: *const Handle, count: u32) {
    if let Some(h) = unsafe { s.as_ref() } {
        let _ = catch_unwind(AssertUnwindSafe(|| h.session.committed(count)));
    }
}
