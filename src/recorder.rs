//! Microphone capture with cpal into an in-memory f32 buffer.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::sync::{Arc, Mutex, OnceLock, mpsc};

pub struct Recording {
    stream: cpal::Stream,
    buf: Arc<Mutex<Vec<f32>>>,
    pub channels: u16,
    pub rate: u32,
}

/// Runs `job` on one long-lived audio thread. Windows keeps cpal's shared audio objects in the
/// COM apartment of the thread that made them; a fresh thread per recording left them in a dead
/// one and the second recording failed with "Cannot change thread mode after it is set".
fn on_audio_thread(job: impl FnOnce() + Send + 'static) {
    type Job = Box<dyn FnOnce() + Send>;
    static TX: OnceLock<mpsc::Sender<Job>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::spawn(move || rx.into_iter().for_each(|job| job()));
        tx
    });
    let _ = tx.send(Box::new(job));
}

/// A stuck audio driver can block opening the microphone for good: wait on the audio thread,
/// so wspr shows an error instead of freezing.
pub fn start() -> Result<Recording, String> {
    let (tx, rx) = mpsc::channel();
    on_audio_thread(move || drop(tx.send(open())));
    rx.recv_timeout(std::time::Duration::from_secs(5))
        .unwrap_or_else(|_| {
            Err("The microphone does not respond. Restarting the computer usually helps.".into())
        })
}

fn open() -> Result<Recording, String> {
    let device = cpal::default_host()
        .default_input_device()
        .ok_or("No microphone found")?;
    let cfg = device
        .default_input_config()
        .map_err(|e| format!("Microphone: {e}"))?;
    let buf = Arc::new(Mutex::new(Vec::new()));
    let (channels, rate, format) = (cfg.channels(), cfg.sample_rate(), cfg.sample_format());
    let config: cpal::StreamConfig = cfg.into();
    let stream = match format {
        SampleFormat::F32 => build::<f32>(&device, &config, buf.clone()),
        SampleFormat::I16 => build::<i16>(&device, &config, buf.clone()),
        SampleFormat::U16 => build::<u16>(&device, &config, buf.clone()),
        SampleFormat::I32 => build::<i32>(&device, &config, buf.clone()),
        f => return Err(format!("Unsupported audio format: {f}")),
    }?;
    stream.play().map_err(|e| format!("Microphone: {e}"))?;
    Ok(Recording {
        stream,
        buf,
        channels,
        rate,
    })
}

fn build<S>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    buf: Arc<Mutex<Vec<f32>>>,
) -> Result<cpal::Stream, String>
where
    S: SizedSample,
    f32: FromSample<S>,
{
    device
        .build_input_stream(
            *config,
            move |data: &[S], _: &cpal::InputCallbackInfo| {
                if let Ok(mut b) = buf.lock() {
                    b.extend(data.iter().map(|s| s.to_sample::<f32>()));
                }
            },
            |_| {},
            None,
        )
        .map_err(|e| format!("Microphone: {e}"))
}

impl Recording {
    /// Seconds of audio captured so far.
    pub fn seconds(&self) -> f32 {
        let n = self.buf.lock().map(|b| b.len()).unwrap_or(0);
        n as f32 / (self.rate as f32 * self.channels.max(1) as f32)
    }

    /// Stop the stream and return the interleaved samples.
    pub fn finish(self) -> Vec<f32> {
        let samples = std::mem::take(&mut *self.buf.lock().unwrap_or_else(|p| p.into_inner()));
        // Closing can block on a stuck audio driver as well.
        let stream = self.stream;
        on_audio_thread(move || drop(stream));
        samples
    }
}
