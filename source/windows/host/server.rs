use super::{Runtime, Session, wire};
use std::{
    collections::HashMap,
    fs::File,
    io::{self, Read, Write},
    rc::Rc,
    sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel},
    thread,
    time::Duration,
};
fn dispatch(session: &mut Session, key: wire::Key) -> Option<Vec<u8>> {
    use inkflow_core::session::Event;
    use wire::{DELETE_PRESS, ENTER_PRESS, MODE_EN, MODE_ZH, TEXT_PRESS};
    match key.code {
        wire::COMMITTED => session.committed(key.row),
        MODE_ZH | MODE_EN => session.language_changed(key.code == MODE_ZH),
        ENTER_PRESS => session.text_press(Event::Enter),
        DELETE_PRESS => session.text_press(Event::Delete),
        TEXT_PRESS => session.text_press(Event::Typing),
        _ => {
            if session.page.raw.is_empty() && key.token == 0 {
                session.set_private(key.private);
            }
            let reply = if key.code == inkflow_core::session::UI {
                session.ui_command(key.token, &key.command)
            } else {
                session.live_key(key.code, key.shift, key.token, key.row)
            };
            let mut result = match reply {
                Ok(result) => result,
                Err(5) => return Some(wire::empty()),
                Err(_) => return None,
            };
            let trailing =
                key.paired && !key.private && session.complete_pair(key.code, &mut result);
            return wire::reply(&session.page, &result, trailing);
        }
    }
    Some(wire::empty())
}

enum Message {
    Focus(u64, String),
    Key(u64, wire::Key, SyncSender<Option<Vec<u8>>>),
    Closed(u64),
}

fn client(mut file: File, id: u64, sender: SyncSender<Message>) {
    let Some(app) = wire::context(&mut file) else {
        return;
    };
    if sender.send(Message::Focus(id, app)).is_err() {
        return;
    }
    let (tx, rx) = sync_channel(1);
    let mut request = [0u8; wire::REQUEST];
    while file.read_exact(&mut request).is_ok() {
        let Some(mut key) = wire::request(&request) else {
            break;
        };
        if key.code == inkflow_core::session::UI {
            let mut bytes = vec![0; key.row as usize];
            if file.read_exact(&mut bytes).is_err() {
                break;
            }
            let Ok(text) = String::from_utf8(bytes) else {
                break;
            };
            key.command = text;
        }
        if sender.send(Message::Key(id, key, tx.clone())).is_err() {
            break;
        }
        let Ok(Some(bytes)) = rx.recv() else { break };
        if file.write_all(&bytes).is_err() {
            break;
        }
    }
    let _ = sender.send(Message::Closed(id));
}

pub fn run(rt: Rc<Runtime>) -> io::Result<()> {
    let (tx, rx) = sync_channel(64);
    let listener = thread::spawn(move || {
        super::listener::accept(wire::PIPE_VERSION, move |file, id| {
            client(file, id, tx.clone())
        })
    });
    let mut sessions = HashMap::<u64, Session>::new();
    // Match the shared core's 30s idle policy. Sleep without a periodic
    // wakeup after trimming. Session::idle preserves unfinished compositions.
    let mut trim = false;
    loop {
        let message = if trim {
            match rx.recv_timeout(Duration::from_secs(30)) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => {
                    for session in sessions.values_mut() {
                        session.idle();
                    }
                    trim = false;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            let Ok(message) = rx.recv() else { break };
            message
        };
        match message {
            Message::Focus(id, app) => {
                let mut session = Session::new(rt.clone());
                session.focus(&app);
                sessions.insert(id, session);
            }
            Message::Closed(id) => {
                sessions.remove(&id);
                trim &= !sessions.is_empty();
            }
            Message::Key(id, key, tx) => {
                let _ = tx.send(sessions.get_mut(&id).and_then(|s| dispatch(s, key)));
                trim = true;
            }
        }
    }
    listener
        .join()
        .map_err(|_| io::Error::other("pipe listener failed"))?
}
