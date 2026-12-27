//! C ABI for native frontends. Safety contract in input.h: handles are owned, single-threaded.
//! The host copies a frame before invoking any reentrant UI calls.
use crate::{config::Runtime, session::Session};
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
    diagnostic: u32,
    caret: u32,
    focus_end: u32,
    offset: u32,
    selected: u32,
    size: u32,
    count: u32,
    commit: *const c_char,
    raw: *const c_char,
    display: *const c_char,
    words: [*const c_char; 9],
    actions: [u32; 9],
    chinese: u32,
    url: u32,
    prediction: u32,
    tool: u32,
    has_next: u32,
}
pub struct Handle {
    session: Session,
    strings: [Vec<u8>; 12],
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
pub unsafe extern "C" fn ink_finish_preparation(rt: *const Rc<Runtime>) {
    if let Some(rt) = unsafe { rt.as_ref() } {
        let _ = catch_unwind(AssertUnwindSafe(|| rt.finish()));
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_session_new(rt: *const Rc<Runtime>) -> *mut Handle {
    if rt.is_null() {
        return ptr::null_mut();
    }
    Box::into_raw(Box::new(Handle {
        session: Session::new(unsafe { (*rt).clone() }),
        strings: Default::default(),
    }))
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_session_free(s: *mut Handle) {
    if !s.is_null() {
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
pub unsafe extern "C" fn ink_scene(s: *mut Handle, name: *const c_char) {
    if s.is_null() || name.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*s).session
            .set_scene(CStr::from_ptr(name).to_str().unwrap_or_default());
    }));
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_preceding(s: *mut Handle, text: *const c_char) {
    if s.is_null() || text.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*s).session
            .preceding(CStr::from_ptr(text).to_str().unwrap_or_default());
    }));
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_idle(s: *mut Handle) {
    if let Some(h) = unsafe { s.as_mut() } {
        let _ = catch_unwind(AssertUnwindSafe(|| h.session.idle()));
        h.strings = Default::default();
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
        h.strings = Default::default()
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn ink_shutdown() -> i32 {
    catch_unwind(msime_engine::shutdown).map_or(7, |_| 0)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_text_press(rt: *const Rc<Runtime>, kind: u32) {
    use inkflow_sound::Event;
    let event = match kind {
        0 => Event::Typing,
        1 => Event::Delete,
        2 => Event::Enter,
        _ => return,
    };
    if let Some(rt) = unsafe { rt.as_ref() } {
        let _ = catch_unwind(AssertUnwindSafe(|| rt.play(event)));
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_language_changed(rt: *const Rc<Runtime>, chinese: u32) {
    if let Some(rt) = unsafe { rt.as_ref() } {
        let _ = catch_unwind(AssertUnwindSafe(|| rt.language_changed(chinese != 0)));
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
    unsafe { process(s, key, shift, token, row, out, true) }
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
    unsafe { process(s, key, shift, token, row, out, false) }
}
unsafe fn process(
    s: *mut Handle,
    key: u32,
    shift: u32,
    token: u64,
    row: u32,
    out: *mut Frame,
    live: bool,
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
        let (r, diagnostic) = match dispatch(&mut h.session, key, shift != 0, token, row) {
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
        let mut words = [ptr::null(); 9];
        for (i, w) in p.words.iter().enumerate() {
            words[i] = save(3 + i, w)
        }
        unsafe {
            *out = Frame {
                token: p.token,
                handled: r.handled as u32,
                diagnostic,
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
                prediction: p.prediction as u32,
                tool: p.tool,
                has_next: p.has_next as u32,
            }
        };
        0
    }))
    .unwrap_or(7)
}
