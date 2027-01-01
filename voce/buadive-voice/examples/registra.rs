//! Registra quello che esce dalle casse, finché non compare `<file>.basta`: `registra uscita.wav`.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn main() {
    let uscita = std::env::args().nth(1).expect("dove scrivere");
    let device = cpal::default_host().default_output_device().expect("nessuna cassa");
    let config = device.default_output_config().unwrap();
    println!("{} {config:?}", device.name().unwrap_or_default());
    let (rate, channels) = (config.sample_rate().0, config.channels() as usize);
    // I vuoti non arrivano: si tiene il momento di ogni pezzo e si rimette il silenzio.
    let sentito: Arc<Mutex<Vec<f32>>> = Arc::default();
    let da = Instant::now();
    let dentro = Arc::clone(&sentito);
    let stream = device.build_input_stream(&config.into(), move |data: &[f32], _: &_| {
        let mut s = dentro.lock().unwrap();
        let posto = (da.elapsed().as_secs_f64() * f64::from(rate)) as usize;
        let n = data.len() / channels;
        if posto > s.len() + n + rate as usize / 10 { s.resize(posto - n, 0.) }
        s.extend(data.chunks_exact(channels).map(|f| f.iter().sum::<f32>() / channels as f32));
    }, |e| eprintln!("{e}"), None).unwrap();
    stream.play().unwrap();
    while !std::path::Path::new(&format!("{uscita}.basta")).exists() && da.elapsed() < Duration::from_secs(300) {
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(stream);
    let s = sentito.lock().unwrap();
    let picco = s.iter().fold(0f32, |a, b| a.max(b.abs()));
    println!("{:.1} s, picco {picco:.3}", s.len() as f32 / rate as f32);
    let corpo: Vec<u8> = s.iter().flat_map(|v| ((v.clamp(-1., 1.) * 32_767.) as i16).to_le_bytes()).collect();
    let mut w = b"RIFF".to_vec();
    w.extend((36 + corpo.len() as u32).to_le_bytes());
    w.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    w.extend(rate.to_le_bytes());
    w.extend((rate * 2).to_le_bytes());
    w.extend(b"\x02\0\x10\0data");
    w.extend((corpo.len() as u32).to_le_bytes());
    w.extend(corpo);
    std::fs::write(uscita, w).unwrap();
}
