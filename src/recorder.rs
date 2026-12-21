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

#[cfg(any(windows, test))]
fn recover_activation<T>(
    result: Result<T, String>,
    retry: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    // CPAL exposes RPC_E_CHANGED_MODE only in the error message.
    match result {
        Err(e) if e.contains("(os error -2147417850)") => {
            retry().map_err(|e| format!("Microphone endpoint retry failed: {e}"))
        }
        other => other,
    }
}

fn open() -> Result<Recording, String> {
    let host = cpal::default_host();
    let device = host.default_input_device().ok_or("No microphone found")?;
    let result = open_device(&device);
    #[cfg(windows)]
    let result = recover_activation(result, || {
        crate::app::log("Microphone RPC_E_CHANGED_MODE (-2147417850); retrying by endpoint ID");
        // A specific WASAPI endpoint uses IMMDevice::Activate instead of
        // repeating the failed ActivateAudioInterfaceAsync call.
        let id = device.id().map_err(|e| format!("Device ID: {e}"))?;
        let endpoint = host.device_by_id(&id).ok_or("Microphone disconnected")?;
        let recording = open_device(&endpoint)?;
        crate::app::log("Microphone recovered by endpoint ID");
        Ok(recording)
    });
    result
}

fn open_device(device: &cpal::Device) -> Result<Recording, String> {
    let cfg = device
        .default_input_config()
        .map_err(|e| format!("Microphone configuration: {e}"))?;
    let buf = Arc::new(Mutex::new(Vec::new()));
    let (channels, rate, format) = (cfg.channels(), cfg.sample_rate(), cfg.sample_format());
    let config: cpal::StreamConfig = cfg.into();
    let stream = match format {
        SampleFormat::F32 => build::<f32>(device, &config, buf.clone()),
        SampleFormat::I16 => build::<i16>(device, &config, buf.clone()),
        SampleFormat::U16 => build::<u16>(device, &config, buf.clone()),
        SampleFormat::I32 => build::<i32>(device, &config, buf.clone()),
        f => return Err(format!("Unsupported audio format: {f}")),
    }?;
    stream
        .play()
        .map_err(|e| format!("Microphone start: {e}"))?;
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
        .map_err(|e| format!("Microphone stream: {e}"))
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

#[test]
fn retry_only_changed_mode() {
    let err = "Microphone configuration: Failed to get audio client: (os error -2147417850)";
    assert_eq!(recover_activation(Err(err.into()), || Ok(42)), Ok(42));
    assert_eq!(recover_activation(Ok(7), || panic!()), Ok(7));
    let denied = Err::<(), _>("Access denied".to_string());
    assert_eq!(recover_activation(denied.clone(), || panic!()), denied);
}
