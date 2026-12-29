use super::{Runtime, Session, sample, wire};
use std::{
    collections::HashMap,
    fs::File,
    io::{self, Read, Write},
    rc::Rc,
    sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel},
    thread,
    time::{Duration, Instant},
};
fn dispatch(session: &mut Session, key: wire::Key) -> Option<Vec<u8>> {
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
    wire::reply(&session.page, &result, trailing)
}

enum Message {
    Open(u64, String, u64),
    Feedback(u64, String, u32, u32),
    Key(u64, wire::Key, Instant, SyncSender<Option<Vec<u8>>>),
    Closed(u64),
}

fn client(mut file: File, id: u64, sender: SyncSender<Message>) {
    let Some((app, source, feedback)) = wire::context(&mut file) else {
        return;
    };
    if !feedback && sender.send(Message::Open(id, app.clone(), source)).is_err() {
        return;
    }
    let (tx, rx) = sync_channel(1);
    let mut request = [0u8; wire::REQUEST];
    let mut bound = false;
    while file.read_exact(&mut request).is_ok() {
        // Leave room for the reply within the client's 200 ms transfer limit.
        let deadline = Instant::now() + Duration::from_millis(170);
        let Some(mut key) = wire::request(&request) else {
            break;
        };
        let notice = matches!(
            key.code,
            wire::FOCUS
                | wire::COMMITTED
                | wire::BLUR
                | wire::MODE_ZH
                | wire::MODE_EN
                | wire::ENTER_PRESS
                | wire::DELETE_PRESS
                | wire::TEXT_PRESS
        );
        if feedback != notice {
            break;
        }
        if feedback {
            // One foreground source per feedback connection. Reject a second
            // bind, or any notification arriving before the initial focus.
            if bound != (key.code != wire::FOCUS) {
                break;
            }
            if sender
                .send(Message::Feedback(source, app.clone(), key.code, key.row))
                .is_err()
            {
                break;
            }
            bound = key.code != wire::BLUR;
            if file.write_all(&wire::empty()).is_err() || !bound {
                break;
            }
            continue;
        }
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
        if sender.try_send(Message::Key(id, key, deadline, tx.clone())).is_err() {
            sample::send(wire::SAMPLE_QUEUE_FULL, 1);
            break;
        }
        let Ok(Some(bytes)) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now()) + Duration::from_millis(10)) else {
            if Instant::now() >= deadline { sample::send(wire::SAMPLE_TIMEOUT, 1); }
            break
        };
        if file.write_all(&bytes).is_err() {
            break;
        }
    }
    if !feedback {
        let _ = sender.send(Message::Closed(id));
    } else if bound {
        let _ = sender.send(Message::Feedback(source, app, wire::BLUR, 0));
    }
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
            Message::Feedback(source, app, code, count) => {
                use inkflow_core::session::Event;
                match code {
                    wire::FOCUS => rt.focus_events(source, &app),
                    wire::BLUR => rt.blur_events(source),
                    wire::COMMITTED => rt.publish(source, Event::Committed(count)),
                    wire::MODE_ZH => rt.publish(source, Event::Chinese),
                    wire::MODE_EN => rt.publish(source, Event::English),
                    wire::ENTER_PRESS => rt.publish(source, Event::Enter),
                    wire::DELETE_PRESS => rt.publish(source, Event::Delete),
                    wire::TEXT_PRESS => rt.publish(source, Event::Typing),
                    _ => unreachable!(),
                }
            }
            Message::Open(id, app, source) => {
                let mut session = Session::new(rt.clone());
                session.bind_source(&app, source);
                sessions.insert(id, session);
            }
            Message::Closed(id) => {
                sessions.remove(&id);
                trim &= !sessions.is_empty();
            }
            Message::Key(id, key, deadline, tx) => {
                let reply = if Instant::now() >= deadline {
                    None
                } else {
                    inkflow_core::with_engine_deadline(deadline, || {
                        sessions.get_mut(&id).and_then(|s| dispatch(s, key))
                    })
                };
                let _ = tx.send(reply);
                trim = true;
            }
        }
    }
    listener
        .join()
        .map_err(|_| io::Error::other("pipe listener failed"))?
}
