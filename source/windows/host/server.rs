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
enum Message {
    Key(u64, wire::Key, SyncSender<Option<Vec<u8>>>),
    Closed(u64),
}

fn client(mut file: File, id: u64, sender: SyncSender<Message>) {
    let (tx, rx) = sync_channel(1);
    let mut request = [0u8; wire::REQUEST];
    while file.read_exact(&mut request).is_ok() {
        let Some(key) = wire::request(&request) else {
            break;
        };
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
        super::listener::accept("v3", move |file, id| client(file, id, tx.clone()))
    });
    let mut sessions = HashMap::<u64, Session>::new();
    // Match the shared core's 30s idle policy. Sleep without a periodic
    // wakeup after trimming. Session::idle preserves unfinished compositions,
    // pending predictions and the in-session punctuation preference.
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
            Message::Closed(id) => {
                sessions.remove(&id);
                trim &= !sessions.is_empty();
            }
            Message::Key(id, key, tx) => {
                let session = sessions
                    .entry(id)
                    .or_insert_with(|| Session::new(rt.clone()));
                let _ = tx.send(wire::reply(session, key));
                trim = true;
            }
        }
    }
    listener
        .join()
        .map_err(|_| io::Error::other("pipe listener failed"))?
}
