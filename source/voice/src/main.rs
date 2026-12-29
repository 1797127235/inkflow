//! Private child of the input host. stdin carries B(egin), T(est) and S(top).
//! Never expose audio, recognized text or device names in diagnostic output.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream};
use std::ffi::{CStr, c_char, c_void};
use std::io::{self, Read, Write};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, SyncSender},
};
use std::time::Duration;

mod devices;

type Handle = *const c_void;
unsafe extern "C" {
    fn voice_model() -> Handle;
    fn voice_free(model: Handle);
    fn voice_begin(model: Handle) -> Handle;
    fn voice_end(stream: Handle);
    fn voice_feed(
        model: Handle,
        stream: Handle,
        rate: i32,
        pcm: *const f32,
        count: i32,
        finish: i32,
        out: *mut c_char,
        capacity: usize,
    ) -> i32;
}

struct Model(Handle);
impl Drop for Model {
    fn drop(&mut self) {
        unsafe { voice_free(self.0) }
    }
}
struct Utterance(Handle);
impl Drop for Utterance {
    fn drop(&mut self) {
        unsafe { voice_end(self.0) }
    }
}

struct Audio {
    rate: u32,
    packets: Receiver<Vec<f32>>,
    failed: Arc<AtomicBool>,
}

fn capture<T: SizedSample>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    tx: SyncSender<Vec<f32>>,
    failed: Arc<AtomicBool>,
) -> Result<Stream, cpal::Error>
where
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let error = failed.clone();
    device.build_input_stream(
        config,
        move |data: &[T], _| {
            let samples = data
                .chunks_exact(channels)
                .map(|frame| {
                    frame.iter().map(|v| f32::from_sample_(*v)).sum::<f32>() / channels as f32
                })
                .collect();
            // Never wait for inference in the audio callback. Reject a truncated utterance.
            if tx.try_send(samples).is_err() {
                failed.store(true, Ordering::Release);
            }
        },
        move |e| {
            if e.kind() != cpal::ErrorKind::RealtimeDenied {
                error.store(true, Ordering::Release);
            }
        },
        None,
    )
}

fn microphone(device: cpal::Device) -> Option<(Stream, Audio)> {
    let cfg = device.default_input_config().ok()?;
    let rate = cfg.sample_rate();
    if cfg.channels() == 0 || !(8000..=192000).contains(&rate) {
        return None;
    }
    let (tx, packets) = mpsc::sync_channel(1024);
    let failed = Arc::new(AtomicBool::new(false));
    let stream = match cfg.sample_format() {
        SampleFormat::I16 => capture::<i16>(&device, cfg.into(), tx, failed.clone()),
        SampleFormat::I32 => capture::<i32>(&device, cfg.into(), tx, failed.clone()),
        SampleFormat::U16 => capture::<u16>(&device, cfg.into(), tx, failed.clone()),
        SampleFormat::F32 => capture::<f32>(&device, cfg.into(), tx, failed.clone()),
        _ => return None,
    }
    .ok()?;
    stream.play().ok()?;
    Some((
        stream,
        Audio {
            rate,
            packets,
            failed,
        },
    ))
}

fn emit(kind: char, text: &str) {
    let mut out = io::stdout().lock();
    if writeln!(out, "{kind}{text}")
        .and_then(|_| out.flush())
        .is_err()
    {
        std::process::exit(0);
    }
}

fn punctuation(input: &str, mode: &str) -> String {
    let is_mark = |c: char| "，。？！、；：…,.?!;:".contains(c);
    match mode {
        "trim" => input
            .trim_end_matches(|c: char| is_mark(c) || c.is_whitespace())
            .to_owned(),
        "space" => {
            let mut out = String::new();
            let mut gap = false;
            let mut chars = input.chars().peekable();
            while let Some(c) = chars.next() {
                // Keep decimal points and thousands separators within numbers.
                let number = matches!(c, '.' | ',' | ':')
                    && out.ends_with(|v: char| v.is_ascii_digit())
                    && chars.peek().is_some_and(char::is_ascii_digit);
                if c.is_whitespace() || (is_mark(c) && !number) {
                    gap = !out.is_empty();
                } else {
                    if gap {
                        out.push(' ');
                    }
                    out.push(c);
                    gap = false;
                }
            }
            out
        }
        _ => input.to_owned(),
    }
}

fn recognize(
    model: &Model,
    audio: Audio,
    meter: bool,
    mut preview: impl FnMut(&str),
) -> Option<String> {
    let ptr = unsafe { voice_begin(model.0) };
    if ptr.is_null() {
        return None;
    }
    let stream = Utterance(ptr);
    let mut level = 0.;
    let mut count = 0;
    let mut confirmed = String::new();
    let mut last = String::new();
    loop {
        // Stream drop closes the producer first. Drain queued speech, then
        // flush the encoder's right context without waiting 1.2 real seconds.
        let (samples, finish) = match audio.packets.recv_timeout(Duration::from_secs(4)) {
            Ok(v) => (v, false),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                (vec![0.; audio.rate as usize * 12 / 10], true)
            }
            Err(_) => return None,
        };
        if audio.failed.load(Ordering::Acquire) {
            return None;
        }
        if samples.is_empty() {
            continue;
        }
        if meter && !finish {
            level = samples.iter().fold(level, |a: f32, b| a.max(b.abs()));
            count += samples.len();
            if count >= audio.rate as usize / 12 {
                // Map the useful speech range (-60 .. 0 dBFS) to the meter.
                let percent = ((1. + level.log10() / 3.).clamp(0., 1.) * 100.) as u8;
                emit('L', &percent.to_string());
                count = 0;
                level = 0.;
            }
        }
        let mut buf = [0 as c_char; 8192];
        // Both handles live through this synchronous call. The C adapter
        // copies a terminated result into buf before releasing sherpa's text.
        let state = unsafe {
            voice_feed(
                model.0,
                stream.0,
                audio.rate as i32,
                samples.as_ptr(),
                samples.len().try_into().ok()?,
                finish as i32,
                buf.as_mut_ptr(),
                buf.len(),
            )
        };
        if state < 0 {
            return None;
        }
        if state == 0 {
            continue;
        }
        let raw = unsafe { CStr::from_ptr(buf.as_ptr()) }.to_str().ok()?;
        let mut text = confirmed.clone();
        for ch in raw.chars().filter(|c| !c.is_control()) {
            if ch == ' ' && text.ends_with(['，', '。', '！', '？', '、', '：', '；']) {
                continue;
            }
            text.push(ch);
        }
        if text.len() > 8192 {
            return None;
        }
        if finish {
            return Some(text.trim().to_owned());
        }
        if state == 2 {
            confirmed.clone_from(&text);
        }
        if last != text {
            preview(&text);
            last = text;
        }
    }
}

fn run() -> Option<()> {
    let exe = std::env::current_exe().ok()?;
    let root = exe.parent()?.parent()?;
    #[cfg(target_os = "linux")]
    let root = root.parent()?;
    std::env::set_current_dir(root.join("resources/voice")).ok()?;
    let (requests, rx) = mpsc::sync_channel(1);
    let (keys, commands) = mpsc::sync_channel(2);
    std::thread::spawn(move || {
        for key in io::stdin().lock().bytes() {
            let Ok(key) = key else { break };
            if keys.send(key).is_err() {
                break;
            }
        }
        // Parent disappeared, even if the microphone or recognizer is stalled.
        std::process::exit(0);
    });
    std::thread::spawn(move || {
        while let Ok(cmd @ (b'B' | b'T')) = commands.recv() {
            let Some(prefs) = devices::settings() else { break };
            if prefs["voice_enabled"] != true {
                break;
            }
            let Some((stream, audio)) = devices::open(&prefs) else {
                break;
            };
            let cue = prefs["voice_cue"] == true;
            let quiet = if prefs["voice_mute"] == true {
                devices::Quiet::start()
            } else {
                None
            };
            if cue {
                devices::cue(true);
            }
            emit('R', "");
            if requests.send((audio, prefs, cmd == b'T')).is_err() {
                return;
            }
            if !matches!(commands.recv_timeout(Duration::from_secs(120)), Ok(b'S')) {
                break;
            }
            drop(stream);
            drop(quiet);
            if cue {
                devices::cue(false);
            }
        }
        emit('E', "mic");
        std::process::exit(1);
    });
    let mut model = None;
    loop {
        // Cold load overlaps recording. No microphone is kept open between presses.
        let (audio, prefs, meter) = match rx.recv_timeout(Duration::from_secs(90)) {
            Ok(audio) => audio,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                model = None;
                continue;
            }
            Err(_) => return None,
        };
        if model.is_none() {
            let ptr = unsafe { voice_model() };
            if ptr.is_null() {
                return None;
            }
            model = Some(Model(ptr));
        }
        let mode = prefs["voice_punctuation"].as_str()?;
        let text = recognize(model.as_ref()?, audio, meter, |s| {
            if prefs["voice_preview"] == true {
                emit('P', &punctuation(s, mode));
            }
        })?;
        emit('D', &punctuation(&text, mode));
    }
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--devices") => return devices::list(),
        Some("--quiet") => return devices::quiet(),
        _ => {}
    }
    if run().is_none() {
        emit('E', "model");
    }
}
