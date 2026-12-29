//! Short, embedded keyboard recordings. The audio thread never receives keys or text.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, SyncSender},
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Typing,
    Delete,
    Select,
    Commit,
    Chinese,
    English,
    Enter,
    EnterCommit,
}

pub const EVENTS: [(Event, &str, &str); 5] = [
    (Event::Typing, "sound_typing", "sound_typing_volume"),
    (Event::Delete, "sound_delete", "sound_delete_volume"),
    (Event::Select, "sound_select", "sound_select_volume"),
    (Event::Commit, "sound_commit", "sound_commit_volume"),
    (Event::Chinese, "sound_switch", "sound_switch_volume"),
];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Pack {
    #[default]
    Rainy75,
    Hhkb,
    Blue,
    Laptop,
    Typewriter,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Config {
    enabled: bool,
    pack: Pack,
    master: u8,
    enabled_events: [bool; 5],
    levels: [u8; 5],
}
const RECORDINGS: [(&str, &str, Pack); 5] = [
    ("paw", "轻雨 · Rainy 75", Pack::Rainy75),
    ("wood", "静电容 · HHKB", Pack::Hhkb),
    ("mechanical", "青轴 · Cherry MX", Pack::Blue),
    ("laptop", "薄键 · MacBook", Pack::Laptop),
    ("typewriter", "打字机", Pack::Typewriter),
];
pub fn recordings() -> impl Iterator<Item = (&'static str, &'static str)> {
    RECORDINGS.iter().map(|&(id, name, _)| (id, name))
}

impl Config {
    // Both input.conf and the settings preview use the same published values.
    pub fn set(&mut self, field: &str, value: &str) -> bool {
        let toggle = |slot: &mut bool| {
            *slot = match value {
                "1" => true,
                "0" => false,
                _ => return false,
            };
            true
        };
        let volume = |slot: &mut u8| {
            let Ok(level) = value.parse::<u8>() else { return false; };
            if level > 100 || level.to_string() != value { return false; }
            *slot = level;
            true
        };
        match field {
            "sound_enabled" => toggle(&mut self.enabled),
            "sound_pack" => {
                let Some(&(_, _, pack)) = RECORDINGS.iter().find(|(id, _, _)| *id == value)
                    else { return false; };
                self.pack = pack;
                true
            }
            "sound_volume" => volume(&mut self.master),
            _ => {
                for (i, (_, flag, level)) in EVENTS.iter().enumerate() {
                    if field == *flag { return toggle(&mut self.enabled_events[i]); }
                    if field == *level { return volume(&mut self.levels[i]); }
                }
                false
            }
        }
    }
    fn cue(&self, event: Event, preview: bool) -> Option<Cue> {
        let i = match event {
            Event::English => Event::Chinese,
            Event::Enter => Event::Typing,
            Event::EnterCommit => Event::Commit,
            other => other,
        } as usize;
        let gain = f32::from(self.master) * f32::from(self.levels[i]) / 10000.;
        (gain > 0. && (preview || (self.enabled && self.enabled_events[i]))).then_some(Cue {
            event,
            pack: self.pack,
            gain,
        })
    }
}
#[derive(Clone, Copy)]
struct Cue {
    event: Event,
    pack: Pack,
    gain: f32,
}

impl Cue {
    fn bell(self) -> bool {
        self.pack == Pack::Typewriter && matches!(self.event, Event::Enter | Event::EnterCommit)
    }
}

// One worker per live host, shared by all its input contexts. Device discovery,
// stream startup and recovery stay off the input thread. Drop excess events.
#[derive(Default)]
pub struct Player {
    worker: Option<(SyncSender<Cue>, std::thread::JoinHandle<()>)>,
    last_select: Option<Instant>,
}
impl Player {
    pub fn play(&mut self, config: Config, event: Event, preview: bool) {
        let Some(cue) = config.cue(event, preview) else {
            return;
        };
        // Coalesce only fast wheel navigation. Distinct keystrokes, including
        // repeated letters and backspaces, each get their own attack.
        if event == Event::Select && !preview {
            let now = Instant::now();
            if self
                .last_select
                .is_some_and(|at| now.duration_since(at) < Duration::from_millis(52))
            {
                return;
            }
            self.last_select = Some(now);
        }
        if self.worker.is_none() {
            let (tx, rx) = mpsc::sync_channel(3);
            let Ok(thread) = std::thread::Builder::new()
                .name("inkflow-sound".into())
                .spawn(move || run(rx))
            else {
                return;
            };
            self.worker = Some((tx, thread));
        }
        if let Some((tx, _)) = &self.worker {
            let _ = tx.try_send(cue);
        }
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        if let Some((sender, thread)) = self.worker.take() {
            drop(sender);
            let _ = thread.join();
        }
    }
}

fn run(rx: Receiver<Cue>) {
    while let Ok(first) = rx.recv() {
        let failed = Arc::new(AtomicBool::new(false));
        let (tx, queue) = mpsc::sync_channel(3);
        let _ = tx.try_send(first);
        let Some(_stream) = open(queue, failed.clone()) else {
            // Do not keep trying to open a missing device for every keystroke.
            let until = Instant::now() + Duration::from_secs(2);
            while let Some(wait) = until.checked_duration_since(Instant::now()) {
                if rx.recv_timeout(wait).is_err() {
                    break;
                }
            }
            continue;
        };
        while let Ok(cue) = rx.recv_timeout(Duration::from_secs(4)) {
            if failed.load(Ordering::Relaxed) {
                break;
            }
            let _ = tx.try_send(cue);
        }
        // Close the device after idle, so it can suspend or change outputs.
    }
}
fn open(rx: Receiver<Cue>, failed: Arc<AtomicBool>) -> Option<Stream> {
    let device = cpal::default_host().default_output_device()?;
    let config = device.default_output_config().ok()?;
    match config.sample_format() {
        SampleFormat::F32 => stream::<f32>(device, config.into(), rx, failed),
        SampleFormat::I16 => stream::<i16>(device, config.into(), rx, failed),
        SampleFormat::I32 => stream::<i32>(device, config.into(), rx, failed),
        SampleFormat::U16 => stream::<u16>(device, config.into(), rx, failed),
        _ => None,
    }
}
fn stream<T: SizedSample + FromSample<f32>>(
    device: cpal::Device,
    config: StreamConfig,
    rx: Receiver<Cue>,
    failed: Arc<AtomicBool>,
) -> Option<Stream> {
    let channels = usize::from(config.channels);
    let rate = config.sample_rate as f32;
    // Request a short period on ALSA. WASAPI uses its shared device period.
    #[cfg(target_os = "linux")]
    let config = StreamConfig {
        buffer_size: cpal::BufferSize::Fixed(512),
        ..config
    };
    // Reserve one voice for the bell so typing the next line won't cut its decay.
    let mut voices = [Voice::default(); 4];
    let mut serial = 0usize;
    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                // Spread startup bursts across callbacks instead of starting
                // multiple taps on exactly the same sample.
                if let Ok(cue) = rx.try_recv() {
                    let slot = if cue.bell() { 3 } else { serial % 3 };
                    voices[slot] = Voice::new(cue, rate, serial);
                    serial = serial.wrapping_add(1);
                }
                for frame in data.chunks_mut(channels) {
                    let x: f32 = voices.iter_mut().map(Voice::sample).sum();
                    frame.fill(T::from_sample(x.clamp(-1., 1.)));
                }
            },
            move |e| {
                if !matches!(
                    e.kind(),
                    cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied
                ) {
                    failed.store(true, Ordering::Relaxed);
                }
            },
            None,
        )
        .ok()?;
    stream.play().ok()?;
    Some(stream)
}

// Only these checked-in, fixed-layout PCM WAV banks are accepted. No decoder,
// filesystem access or allocation on the real-time audio thread.
const HEADER: usize = 44;
const FRAMES: usize = 3072; // 96 ms at 32 kHz, including a silent tail
type Bank = [u8; HEADER + 14 * FRAMES * 2];
impl Pack {
    fn bank(self) -> &'static Bank {
        match self {
            Self::Rainy75 => include_bytes!("../samples/rainy75.wav"),
            Self::Hhkb => include_bytes!("../samples/hhkb.wav"),
            Self::Blue => include_bytes!("../samples/blue.wav"),
            Self::Laptop => include_bytes!("../samples/laptop.wav"),
            Self::Typewriter => include_bytes!("../samples/typewriter.wav"),
        }
    }
}

#[derive(Default, Clone, Copy)]
struct Voice {
    pcm: &'static [u8],
    position: f32,
    step: f32,
    gain: f32,
}
impl Voice {
    fn new(cue: Cue, rate: f32, serial: usize) -> Self {
        if cue.bell() {
            const BELL: &[u8; HEADER + 17920 * 2] =
                include_bytes!("../samples/typewriter-enter.wav");
            return Self {
                pcm: &BELL[HEADER..],
                position: 0.,
                step: 32000. / rate,
                gain: cue.gain / 32768.,
            };
        }
        let (slot, level) = match cue.event {
            Event::Typing | Event::Enter => (serial % 8, 0.86),
            Event::Delete => (8 + serial % 2, 0.90),
            Event::Select => (10, 0.63),
            Event::Commit | Event::EnterCommit => (11, 1.0),
            Event::Chinese => (12, 0.88),
            Event::English => (13, 0.88),
        };
        let start = HEADER + slot * FRAMES * 2;
        Self {
            pcm: &cue.pack.bank()[start..start + FRAMES * 2],
            position: 0.,
            step: 32000. / rate,
            gain: cue.gain * level / 32768.,
        }
    }
    fn sample(&mut self) -> f32 {
        let index = self.position as usize;
        let byte = index * 2;
        let Some(pair) = self.pcm.get(byte..byte + 4) else {
            return 0.;
        };
        let a = i16::from_le_bytes([pair[0], pair[1]]) as f32;
        let b = i16::from_le_bytes([pair[2], pair[3]]) as f32;
        let frac = self.position - index as f32;
        self.position += self.step;
        (a + (b - a) * frac) * self.gain
    }
}
