#[allow(dead_code)]
#[path = "../../bindings/generated/pipe.rs"]
mod pipe;
use super::{Page, Render, listener};
use inkflow_panel::join::{Activity, MAX_CANDIDATES};
use std::{
    fs::File,
    io::{self, Read, Write},
    sync::mpsc::{SyncSender, sync_channel},
    thread,
    time::Duration,
};

fn page(data: &[u8]) -> Option<Page> {
    let mut units = data
        .chunks_exact(2)
        .map(|x| u16::from_le_bytes([x[0], x[1]]));
    let selected = usize::from(units.next()?);
    let count = usize::from(units.next()?);
    let number = usize::from(units.next()?) | (usize::from(units.next()?) << 16);
    if count > MAX_CANDIDATES || selected >= count || number == 0 || data.len() % 2 != 0 {
        return None;
    }
    let mut text = || {
        let n = usize::from(units.next()?);
        if n > units.len() {
            return None;
        }
        String::from_utf16(&units.by_ref().take(n).collect::<Vec<_>>()).ok()
    };
    let raw = text()?;
    let words = (0..count).map(|_| text()).collect::<Option<Vec<_>>>()?;
    (units.len() == 0).then_some(Page {
        raw,
        words,
        selected,
        page: number,
        seq: 0,
        activity: "idle",
    })
}

type Frame = Option<(u64, Vec<u8>)>;
type Job = (Page, Option<u64>, SyncSender<Frame>);

fn serve(mut pipe: File, jobs: SyncSender<Job>) -> io::Result<()> {
    let (tx, rx) = sync_channel(1);
    let mut data = vec![0; 32768];
    let mut len = [0u8; 4];
    let mut last = Vec::new();
    let mut revision = None;
    let start = std::time::Instant::now();
    let mut activity = Activity::default();
    loop {
        pipe.read_exact(&mut len)?;
        let n = u32::from_le_bytes(len) as usize;
        if n > data.len() {
            break;
        }
        pipe.read_exact(&mut data[..n])?;
        let Some(mut input) = page(&data[..n]) else {
            break;
        };
        input.activity = activity.observe(&input, start.elapsed().as_secs_f64());
        // A zero-length reply reuses the last full image on this pipe only.
        let cached = revision.filter(|_| last == data[..n]);
        if jobs.send((input, cached, tx.clone())).is_err() {
            break;
        }
        let Ok(Some((version, output))) = rx.recv() else {
            break;
        };
        pipe.write_all(&(output.len() as u32).to_le_bytes())?;
        pipe.write_all(&output)?;
        if !output.is_empty() {
            last.clear();
            last.extend_from_slice(&data[..n]);
            revision = Some(version);
        }
    }
    Ok(())
}

pub(super) fn run(mut renderer: Render) -> io::Result<()> {
    let (tx, rx) = sync_channel::<Job>(8);
    let handle = thread::spawn(move || {
        listener::accept(pipe::PANEL_VERSION, move |file, _| {
            let _ = serve(file, tx.clone());
        })
    });
    loop {
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok((input, cached, reply)) => {
                let frame = renderer.frame(&input, cached).ok();
                let _ = reply.send(frame.map(|pixels| (renderer.revision, pixels)));
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                renderer.live.panel.clear();
                renderer.painter.trim();
            }
            Err(_) => break,
        }
    }
    handle
        .join()
        .map_err(|_| io::Error::other("panel listener failed"))?
}
