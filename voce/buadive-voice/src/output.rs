//! Plays a WAV on the default output, for systems without a player like `afplay`.
//!
//! On Windows the phrases come from Fish Audio as WAV and go straight to the sound card (WASAPI, through
//! `cpal`, which the microphone uses already). Nothing has to decode an MP3, which the N editions of
//! Windows can't do, no file is written and no other program starts. A stop is heard within about 30 ms
//! and the line stays open between two phrases, so the second one starts at once.
use anyhow::{Result, anyhow, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// How long the line stays open after the last phrase. An open one keeps a laptop from sleeping.
const IDLE: Duration = Duration::from_secs(8);
/// A sound cut in the middle of a wave clicks.
const FADE: Duration = Duration::from_millis(6);

/// One sound that is playing or about to. It goes on until its end or `stop`.
#[derive(Clone)]
pub(crate) struct Sound(Arc<State>);

#[derive(Default)]
struct State {
    stopped: AtomicBool,
    /// When the last sample is heard, or why it never will be.
    end: Mutex<Option<Result<Instant, String>>>,
}

impl Sound {
    /// Silent at once, also if it has not started yet.
    pub(crate) fn stop(&self) {
        self.0.stopped.store(true, SeqCst);
    }

    #[cfg(test)]
    pub(crate) fn is_stopped(&self) -> bool {
        self.0.stopped.load(SeqCst)
    }

    /// `None` while it is heard.
    pub(crate) fn finished(&self) -> Option<Result<()>> {
        match &*self.0.end.lock() {
            Some(Ok(end)) if Instant::now() >= *end => Some(Ok(())),
            Some(Err(error)) => Some(Err(anyhow!("{error}"))),
            _ => None,
        }
    }
}

struct Order {
    clip: Clip,
    gain: f32,
    sound: Sound,
}

/// The thread that owns the line to the sound card. It starts with the first phrase.
#[derive(Default)]
pub(crate) struct Output {
    orders: Mutex<Option<mpsc::Sender<Order>>>,
}

impl Output {
    /// Plays `wav` after what is playing has been stopped. `gain` goes from 0 to 1.
    pub(crate) fn start(&self, wav: &[u8], gain: f32) -> Result<Sound> {
        let sound = Sound(Arc::default());
        let order = Order { clip: Clip::from_wav(wav)?, gain, sound: sound.clone() };
        let mut orders = self.orders.lock();
        // The thread ends only with this value or after a panic, and then another one takes its place.
        let Err(mpsc::SendError(order)) = (match &*orders {
            Some(thread) => thread.send(order),
            None => Err(mpsc::SendError(order)),
        }) else {
            return Ok(sound);
        };
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("speaker".into()).spawn(move || run(&rx))?;
        let _ = tx.send(order);
        *orders = Some(tx);
        Ok(sound)
    }

    /// Lasts as long as `wav` without a sound and without a sound card.
    pub(crate) fn silent(wav: &[u8]) -> Result<Sound> {
        let end = Instant::now() + Clip::from_wav(wav)?.length();
        Ok(Sound(Arc::new(State { end: Mutex::new(Some(Ok(end))), ..State::default() })))
    }
}

fn run(orders: &mpsc::Receiver<Order>) {
    let mut line: Option<Line> = None;
    loop {
        let order = match &line {
            None => orders.recv().map_err(mpsc::RecvTimeoutError::from),
            Some(_) => orders.recv_timeout(IDLE),
        };
        match order {
            Ok(order) if order.sound.0.stopped.load(SeqCst) => {}
            Ok(order) => {
                // The user may have put on headphones since the last phrase.
                if !line.as_ref().is_some_and(Line::is_current) {
                    line = None;
                    match Line::open() {
                        Ok(open) => line = Some(open),
                        Err(error) => {
                            tracing::warn!("No sound output: {error:#}");
                            *order.sound.0.end.lock() = Some(Err("Non trovo casse o cuffie da cui parlare.".into()));
                        }
                    }
                }
                if let Some(line) = &line {
                    line.play(order);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if line.as_ref().is_some_and(|line| line.voice.lock().is_none()) {
                    line = None;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// An open stream to one device. It plays silence when there is no voice.
struct Line {
    _stream: cpal::Stream,
    device: String,
    rate: u32,
    voice: Arc<Mutex<Option<Voice>>>,
    broken: Arc<AtomicBool>,
}

impl Line {
    fn open() -> Result<Self> {
        let device = cpal::default_host().default_output_device().ok_or_else(|| anyhow!("no default output"))?;
        let config = device.default_output_config()?;
        let (format, config) = (config.sample_format(), cpal::StreamConfig::from(config));
        let voice: Arc<Mutex<Option<Voice>>> = Arc::default();
        let broken = Arc::new(AtomicBool::new(false));
        let on_error = {
            let (voice, broken) = (Arc::clone(&voice), Arc::clone(&broken));
            move |error: cpal::StreamError| {
                tracing::warn!("The sound output is gone: {error}");
                broken.store(true, SeqCst);
                if let Some(voice) = voice.lock().take() {
                    *voice.sound.0.end.lock() = Some(Err("Le casse o le cuffie si sono staccate mentre parlavo.".into()));
                }
            }
        };
        macro_rules! stream {
            ($sample:ty) => {{
                let (voice, channels, rate) = (Arc::clone(&voice), usize::from(config.channels), config.sample_rate.0);
                device.build_output_stream(&config, move |data: &mut [$sample], info: &cpal::OutputCallbackInfo| {
                    let time = info.timestamp();
                    let delay = time.playback.duration_since(&time.callback).unwrap_or_default();
                    fill(data, channels, rate, delay, &mut voice.lock());
                }, on_error, None)?
            }};
        }
        let stream = match format {
            cpal::SampleFormat::F32 => stream!(f32),
            cpal::SampleFormat::F64 => stream!(f64),
            cpal::SampleFormat::I16 => stream!(i16),
            cpal::SampleFormat::I32 => stream!(i32),
            cpal::SampleFormat::U16 => stream!(u16),
            cpal::SampleFormat::U8 => stream!(u8),
            other => bail!("unsupported sample format {other}"),
        };
        stream.play()?;
        let name = device.name().unwrap_or_default();
        tracing::info!("Voice goes to {name} ({} Hz, {} channels, {format})", config.sample_rate.0, config.channels);
        Ok(Self { _stream: stream, device: name, rate: config.sample_rate.0, voice, broken })
    }

    /// Still the output chosen in the system, and still there.
    fn is_current(&self) -> bool {
        !self.broken.load(SeqCst)
            && cpal::default_host().default_output_device().and_then(|device| device.name().ok()).is_some_and(|name| name == self.device)
    }

    fn play(&self, order: Order) {
        let samples = order.clip.at_rate(self.rate);
        *self.voice.lock() = Some(Voice { samples, at: 0, gain: order.gain, sound: order.sound, fade: 0 });
    }
}

struct Voice {
    samples: Vec<f32>,
    at: usize,
    gain: f32,
    sound: Sound,
    /// Samples written since the stop.
    fade: usize,
}

/// Writes the next samples of the voice, and silence after it. Of a home theatre only the front speakers talk.
fn fill<T: cpal::SizedSample + cpal::FromSample<f32>>(data: &mut [T], channels: usize, rate: u32, delay: Duration, playing: &mut Option<Voice>) {
    let fade = (f64::from(rate) * FADE.as_secs_f64()) as usize;
    let mut frames = data.chunks_mut(channels.max(1)).enumerate();
    if let Some(voice) = playing {
        let stopped = voice.sound.0.stopped.load(SeqCst);
        for (n, frame) in frames.by_ref() {
            let mut sample = voice.samples.get(voice.at).copied().unwrap_or_default() * voice.gain;
            if stopped {
                sample *= 1. - voice.fade as f32 / fade as f32;
                voice.fade += 1;
            }
            voice.at += 1;
            let (front, others) = frame.split_at_mut(channels.min(2));
            front.fill(T::from_sample(sample.clamp(-1., 1.)));
            others.fill(T::EQUILIBRIUM);
            if voice.at >= voice.samples.len() || voice.fade >= fade {
                let heard = Instant::now() + delay + Duration::from_secs_f64(n as f64 / f64::from(rate));
                *voice.sound.0.end.lock() = Some(Ok(heard));
                *playing = None;
                break;
            }
        }
    }
    for (_, frame) in frames {
        frame.fill(T::EQUILIBRIUM);
    }
}

/// Sound of one channel.
#[derive(Debug)]
struct Clip {
    samples: Vec<f32>,
    rate: u32,
}

impl Clip {
    /// Fish Audio sends the sizes before it knows them, so a part that claims to go beyond the end stops there.
    fn from_wav(wav: &[u8]) -> Result<Self> {
        if !is_wav(wav) {
            bail!("L'audio ricevuto non è un WAV.");
        }
        let (mut format, mut rest) = (None, &wav[12..]);
        while let Some((head, after)) = rest.split_at_checked(8) {
            let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
            let (part, next) = after.split_at(size.min(after.len()));
            match &head[..4] {
                b"fmt " if part.len() >= 16 => {
                    let short = |at: usize| u16::from_le_bytes([part[at], part[at + 1]]);
                    format = Some((short(0), short(2), u32::from_le_bytes([part[4], part[5], part[6], part[7]]), short(14)));
                }
                b"data" => {
                    let Some((1, channels @ 1..=8, rate @ 8_000..=192_000, 16)) = format else {
                        bail!("Il WAV ricevuto ha un formato che non so suonare: {format:?}.");
                    };
                    let samples = part.chunks_exact(2 * usize::from(channels)).map(|frame| {
                        frame.chunks_exact(2).map(|two| f32::from(i16::from_le_bytes([two[0], two[1]])) / 32_768.).sum::<f32>() / f32::from(channels)
                    }).collect();
                    return Ok(Self { samples, rate });
                }
                _ => {}
            }
            // Parts start at an even place.
            rest = next.get(size % 2..).unwrap_or_default();
        }
        bail!("Nel WAV ricevuto manca il suono.")
    }

    fn length(&self) -> Duration {
        Duration::from_secs_f64(self.samples.len() as f64 / f64::from(self.rate))
    }

    /// The same sound for a card that runs at another speed: each new sample is the sum of the ones around
    /// it, weighted with a windowed sinc.
    fn at_rate(self, rate: u32) -> Vec<f32> {
        const SIDE: isize = 16;
        /// Places between two samples for which the weights are worked out.
        const STEPS: usize = 256;
        if rate == self.rate || self.samples.is_empty() {
            return self.samples;
        }
        let step = f64::from(self.rate) / f64::from(rate);
        // Going down, what the new rate can't hold has to go, or it comes back as a whistle.
        let cutoff = (1. / step).min(1.) * 0.96;
        let taps = (2 * SIDE) as usize;
        let mut weights = vec![0f32; (STEPS + 1) * taps];
        for (place, row) in weights.chunks_exact_mut(taps).enumerate() {
            let offset = place as f64 / STEPS as f64;
            for (n, weight) in row.iter_mut().enumerate() {
                let x = (n as isize - SIDE + 1) as f64 - offset;
                let angle = std::f64::consts::PI * x * cutoff;
                let sinc = if angle.abs() < 1e-9 { 1. } else { angle.sin() / angle };
                let window = 0.5 + 0.5 * (std::f64::consts::PI * (x / SIDE as f64).clamp(-1., 1.)).cos();
                *weight = (sinc * window * cutoff) as f32;
            }
            let sum: f32 = row.iter().sum();
            row.iter_mut().for_each(|weight| *weight /= sum);
        }
        let len = (self.samples.len() as f64 / step).ceil() as usize;
        (0..len).map(|n| {
            let at = n as f64 * step;
            let (whole, place) = (at as isize, (at.fract() * STEPS as f64).round() as usize);
            let row = &weights[place * taps..][..taps];
            row.iter().enumerate().map(|(k, weight)| {
                let from = whole + k as isize - SIDE + 1;
                usize::try_from(from).ok().and_then(|from| self.samples.get(from)).copied().unwrap_or_default() * weight
            }).sum()
        }).collect()
    }
}

pub(crate) fn is_wav(bytes: &[u8]) -> bool {
    bytes.len() > 44 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WAVE"
}

/// A WAV as Fish Audio sends it: one channel of 16 bits, a part of its own, and sizes not yet known.
#[cfg(test)]
pub(crate) fn wav(rate: u32, samples: impl IntoIterator<Item = f32>) -> Vec<u8> {
    let mut out = b"RIFF\x8a\xff\xff\xffWAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend(b"\x02\0\x10\0fshw\x05\0\0\0FWM\x01\x00\x00data\xff\xff\xff\xff");
    out.extend(samples.into_iter().flat_map(|s| ((s * 32_767.) as i16).to_le_bytes()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f32, seconds: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize).map(|n| (n as f32 * hz * std::f32::consts::TAU / rate as f32).sin() * 0.5).collect()
    }

    fn voice(samples: Vec<f32>, gain: f32) -> Voice {
        Voice { samples, at: 0, gain, sound: Sound(Arc::default()), fade: 0 }
    }

    #[test]
    fn a_wav_with_unknown_sizes_is_read_to_its_end() {
        let clip = Clip::from_wav(&wav(44_100, tone(44_100, 440., 0.5))).unwrap();
        assert_eq!((clip.rate, clip.samples.len(), clip.length()), (44_100, 22_050, Duration::from_millis(500)));
        assert!((clip.samples[25] - (25. * 440. * std::f32::consts::TAU / 44_100.).sin() * 0.5).abs() < 1e-3);
        // Two channels become one.
        let mut stereo = wav(48_000, [0.5, -0.5, 0.5, 0.25]);
        stereo[22] = 2;
        let clip = Clip::from_wav(&stereo).unwrap();
        assert!(clip.samples.len() == 2 && clip.samples[0].abs() < 1e-3 && (clip.samples[1] - 0.375).abs() < 1e-3, "{clip:?}");
    }

    #[test]
    fn anything_else_is_refused() {
        let good = wav(44_100, [0.; 100]);
        let mut float = good.clone();
        float[20] = 3;
        let no_sound = [&good[..36], &[b' '; 20]].concat();
        for bytes in [&b""[..], b"{\"status\":401,\"message\":\"this is not a sound but an error of the server\"}", &float, &no_sound, &good[..40]] {
            assert!(Clip::from_wav(bytes).is_err(), "{:?}", bytes.get(..8));
        }
    }

    #[test]
    fn another_speed_keeps_the_pitch_the_level_and_the_length() {
        for (from, to) in [(44_100, 48_000), (44_100, 96_000), (44_100, 16_000), (44_100, 44_100)] {
            let out = Clip { samples: tone(from, 440., 1.), rate: from }.at_rate(to);
            assert!(out.len().abs_diff(to as usize) <= 1, "{from} to {to}: {}", out.len());
            let expected = tone(to, 440., 1.);
            let middle = to as usize / 4..to as usize * 3 / 4;
            let worst = out[middle.clone()].iter().zip(&expected[middle]).map(|(a, b)| (a - b).abs()).fold(0., f32::max);
            assert!(worst < 0.01, "{from} to {to}: off by {worst}");
        }
        // 12 kHz does not exist at 16 kHz and must not come back as something else.
        let out = Clip { samples: tone(44_100, 12_000., 0.5), rate: 44_100 }.at_rate(16_000);
        assert!(out[1_000..7_000].iter().all(|s| s.abs() < 0.03));
    }

    #[test]
    fn the_voice_goes_to_the_front_speakers_and_then_there_is_silence() {
        let mut playing = Some(voice(vec![0.5; 100], 0.5));
        let sound = playing.as_ref().unwrap().sound.clone();
        let mut data = [1f32; 2 * 64];
        fill(&mut data, 2, 48_000, Duration::ZERO, &mut playing);
        assert!(data.iter().all(|s| *s == 0.25) && sound.finished().is_none());
        fill(&mut data, 2, 48_000, Duration::from_millis(40), &mut playing);
        assert!(data[..72].iter().all(|s| *s == 0.25) && data[72..].iter().all(|s| *s == 0.) && playing.is_none());
        assert!(sound.finished().is_none(), "the card still has to play it");
        std::thread::sleep(Duration::from_millis(50));
        assert!(sound.finished().is_some_and(|end| end.is_ok()));
        let mut playing = Some(voice(vec![0.5; 100], 1.));
        let mut data = [1f32; 6 * 10];
        fill(&mut data, 6, 48_000, Duration::ZERO, &mut playing);
        assert!(data.chunks(6).all(|frame| frame == [0.5, 0.5, 0., 0., 0., 0.]));
        playing = None;
        let mut data = [1u16; 32];
        fill(&mut data, 2, 48_000, Duration::ZERO, &mut playing);
        assert!(data.iter().all(|s| *s == 32_768));
    }

    #[test]
    fn a_stop_fades_out_in_a_few_milliseconds() {
        let mut playing = Some(voice(vec![0.8; 48_000], 1.));
        let sound = playing.as_ref().unwrap().sound.clone();
        let mut data = [0f32; 480];
        fill(&mut data, 1, 48_000, Duration::ZERO, &mut playing);
        sound.stop();
        fill(&mut data, 1, 48_000, Duration::ZERO, &mut playing);
        assert!(playing.is_none());
        assert!(data.windows(2).all(|w| w[1] <= w[0] && w[0] - w[1] < 0.01), "no jump");
        assert!(data[288..].iter().all(|s| *s == 0.));
    }

    /// The real sound card, without a sound. Passes also where there is none, like on a build server.
    #[test]
    fn the_real_output_plays_in_time_and_stops_at_once() {
        let output = Output::default();
        let second = wav(44_100, tone(44_100, 440., 1.));
        let wait = |sound: &Sound| {
            let started = Instant::now();
            loop {
                match sound.finished() {
                    Some(end) => break (end, started.elapsed()),
                    None if started.elapsed() > Duration::from_secs(10) => panic!("the sound never ended"),
                    None => std::thread::sleep(Duration::from_millis(2)),
                }
            }
        };
        let (end, took) = wait(&output.start(&second, 0.).unwrap());
        if let Err(error) = end {
            println!("no sound card here: {error}");
            assert!(cpal::default_host().default_output_device().is_none(), "{error}");
            return;
        }
        println!("first phrase {took:?}");
        assert!(took >= Duration::from_millis(950) && took < Duration::from_secs(4), "{took:?}");
        // The line is open now.
        let (end, took) = wait(&output.start(&second, 0.).unwrap());
        println!("second phrase {took:?}");
        assert!(end.is_ok() && took >= Duration::from_millis(950) && took < Duration::from_millis(1_400), "{took:?}");
        let sound = output.start(&second, 0.).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        sound.stop();
        let (_, took) = wait(&sound);
        println!("stop {took:?}");
        assert!(took < Duration::from_millis(150), "{took:?}");
    }

    #[test]
    fn a_silent_sound_lasts_as_long() {
        let sound = Output::silent(&wav(44_100, [0.; 4_410])).unwrap();
        assert!(sound.finished().is_none());
        std::thread::sleep(Duration::from_millis(110));
        assert!(sound.finished().is_some_and(|end| end.is_ok()));
    }
}
