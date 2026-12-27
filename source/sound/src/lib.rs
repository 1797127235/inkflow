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
impl Config {
    // Both input.conf and the settings preview use the same published values.
    pub fn set(&mut self, field: &str, value: &str) {
        let volume = || value.parse::<u8>().ok().filter(|v| *v <= 100).unwrap_or(0);
        match field {
            "sound_enabled" => self.enabled = value == "1",
            "sound_pack" => {
                self.pack = match value {
                    // Keep the published IDs compatible with saved settings and MCP.
                    "wood" => Pack::Hhkb,
                    "mechanical" => Pack::Blue,
                    "laptop" => Pack::Laptop,
                    "typewriter" => Pack::Typewriter,
                    _ => Pack::Rainy75,
                }
            }
            "sound_volume" => self.master = volume(),
            _ => {
                for (i, (_, toggle, level)) in EVENTS.iter().enumerate() {
                    if field == *toggle {
                        self.enabled_events[i] = value == "1";
                    } else if field == *level {
                        self.levels[i] = volume();
                    }
                }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn master_and_event_gates() {
        let mut config = Config::default();
        config.set("sound_volume", "50");
        for (event, key, level) in EVENTS {
            config.set(level, "80");
            assert!(config.cue(event, false).is_none());
            assert_eq!(config.cue(event, true).unwrap().gain, 0.4);
            config.set("sound_enabled", "1");
            assert!(config.cue(event, false).is_none());
            config.set(key, "1");
            assert_eq!(config.cue(event, false).unwrap().gain, 0.4);
            config.set(level, "0");
            assert!(config.cue(event, true).is_none());
            config.set("sound_enabled", "0");
        }
    }
    #[test]
    fn enter_keeps_its_original_controls_and_only_typewriter_rings() {
        for (enter, ordinary, key, level) in [
            (
                Event::Enter,
                Event::Typing,
                "sound_typing",
                "sound_typing_volume",
            ),
            (
                Event::EnterCommit,
                Event::Commit,
                "sound_commit",
                "sound_commit_volume",
            ),
        ] {
            for pack in PACKS {
                let mut config = Config {
                    pack,
                    master: 50,
                    ..Default::default()
                };
                config.set(level, "80");
                config.set(key, "1");
                assert!(config.cue(enter, false).is_none());
                config.set("sound_enabled", "1");
                let cue = config.cue(enter, false).unwrap();
                assert_eq!(cue.gain, 0.4);
                let normal = config.cue(ordinary, false).unwrap();
                assert!(!normal.bell());
                let mut voice = Voice::new(cue, 48000., 2);
                if pack == Pack::Typewriter {
                    assert!(cue.bell());
                    let samples: Vec<_> = (0..28800).map(|_| voice.sample()).collect();
                    assert!(samples[..960].iter().any(|s| s.abs() > 0.02));
                    assert!(samples[7200..12000].iter().any(|s| s.abs() > 0.002));
                    assert!(samples[26400..].iter().all(|s| *s == 0.));
                } else {
                    let original = Voice::new(normal, 48000., 2);
                    assert_eq!(voice.pcm, original.pcm);
                    assert_eq!(voice.gain, original.gain);
                }
                config.set(key, "0");
                assert!(config.cue(enter, false).is_none());
                config.set(key, "1");
                config.set(level, "0");
                assert!(config.cue(enter, false).is_none());
            }
        }
    }
    #[test]
    fn rapid_presses_are_not_debounced() {
        let mut config = Config {
            enabled: true,
            master: 50,
            ..Default::default()
        };
        for (event, key, level) in EVENTS.into_iter().take(2) {
            config.set(key, "1");
            config.set(level, "75");
            let (tx, rx) = mpsc::sync_channel(3);
            let mut player = Player {
                worker: Some((tx, std::thread::spawn(|| {}))),
                ..Default::default()
            };
            for _ in 0..3 {
                player.play(config, event, false);
            }
            assert_eq!(
                rx.try_iter().map(|cue| cue.event).collect::<Vec<_>>(),
                [event; 3]
            );
        }
    }
    const PACKS: [Pack; 5] = [
        Pack::Rainy75,
        Pack::Hhkb,
        Pack::Blue,
        Pack::Laptop,
        Pack::Typewriter,
    ];

    #[test]
    fn published_pack_ids_select_the_expected_samples() {
        let mut config = Config::default();
        for (id, pack) in ["paw", "wood", "mechanical", "laptop", "typewriter"]
            .into_iter()
            .zip(PACKS)
        {
            config.set("sound_pack", id);
            assert_eq!(config.pack, pack);
        }
    }

    #[test]
    fn banks_are_mono_pcm_with_distinct_faded_takes() {
        let mut takes = std::collections::HashSet::new();
        for pack in PACKS {
            let bank = pack.bank();
            assert_eq!(&bank[..4], b"RIFF");
            assert_eq!(&bank[8..16], b"WAVEfmt ");
            assert_eq!(&bank[16..24], &[16, 0, 0, 0, 1, 0, 1, 0]);
            assert_eq!(&bank[24..28], &32000u32.to_le_bytes());
            assert_eq!(&bank[34..40], b"\x10\0data");
            for take in bank[HEADER..].chunks_exact(FRAMES * 2) {
                assert!(takes.insert(take));
                assert_eq!(take[..2], [0, 0]);
                assert!(take[FRAMES * 2 - 64..].iter().all(|&b| b == 0));
            }
            for rate in [44100., 48000., 96000.] {
                let cue = Cue {
                    event: Event::Typing,
                    pack,
                    gain: 1.,
                };
                let mut first = Vec::new();
                for serial in 0..8 {
                    let mut voice = Voice::new(cue, rate, serial);
                    let attack: Vec<_> = (0..(rate * 0.015) as usize)
                        .map(|_| voice.sample())
                        .collect();
                    assert!(attack.iter().any(|v| v.abs() > 0.02));
                    assert!(!first.contains(&attack));
                    first.push(attack);
                    for _ in 0..(rate * 0.09) as usize {
                        assert!(voice.sample().abs() < 0.34);
                    }
                    assert_eq!(voice.sample(), 0.);
                }
            }
        }
    }
    #[test]
    fn every_pack_has_distinct_finite_short_sounds() {
        let mut rendered = Vec::new();
        for pack in PACKS {
            for event in [
                Event::Typing,
                Event::Delete,
                Event::Select,
                Event::Commit,
                Event::Chinese,
                Event::English,
            ] {
                let mut voice = Voice::new(
                    Cue {
                        event,
                        pack,
                        gain: 1.,
                    },
                    48000.,
                    0,
                );
                let samples: Vec<_> = (0..9600).map(|_| voice.sample()).collect();
                assert!(samples.iter().all(|v| v.is_finite() && v.abs() < 0.5));
                assert!(samples.iter().any(|v| v.abs() > 0.05));
                assert!(samples[9000..].iter().all(|v| *v == 0.));
                assert!(!rendered.contains(&samples));
                rendered.push(samples);
            }
        }
    }
}
