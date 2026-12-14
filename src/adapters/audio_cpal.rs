use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};

use crate::ports::{AudioInput, CapturedAudio, KikuError, MAX_SESSION_DURATION, RawAudio};

use rubato::{Fft, FixedSync, Resampler, audioadapter_buffers::direct::InterleavedSlice};

/// Downmix before storing. At 16 kHz, five minutes of mono PCM16 take 9.6 MB.
pub struct CaptureBuffer {
    pcm: Vec<i16>,
    rate: u32,
    channels: usize,
    frames: usize,
    output_rate: u32,
    converter: Option<Fft<f32>>,
    block: Vec<f32>,
    output: Vec<f32>,
    delay: usize,
    failed: bool,
}

impl CaptureBuffer {
    pub fn new(rate: u32, channels: u16, resample: bool) -> Result<Self, KikuError> {
        if rate == 0 || channels == 0 {
            return Err(KikuError::AudioCapture("invalid microphone format".into()));
        }
        let output_rate = if resample { 16_000 } else { rate };
        let converter = if rate != output_rate {
            Some(
                Fft::new(
                    rate as usize,
                    output_rate as usize,
                    1024,
                    1,
                    FixedSync::Both,
                )
                .map_err(|e| KikuError::AudioCapture(e.to_string()))?,
            )
        } else {
            None
        };
        let delay = converter.as_ref().map_or(0, Resampler::output_delay);
        let output = vec![0.; converter.as_ref().map_or(0, Resampler::output_frames_max)];
        let block = Vec::with_capacity(converter.as_ref().map_or(0, Resampler::input_frames_max));
        Ok(Self {
            pcm: Vec::with_capacity(output_rate as usize * MAX_SESSION_DURATION.as_secs() as usize),
            rate,
            channels: channels.into(),
            frames: 0,
            output_rate,
            converter,
            block,
            output,
            delay,
            failed: false,
        })
    }

    fn pcm16(sample: f32) -> i16 {
        (sample.clamp(-1., 1.) * 32768.).round() as i16
    }

    fn convert_block(&mut self) {
        let Some(fft) = self.converter.as_mut() else {
            return;
        };
        let n = fft.input_frames_next();
        self.block.resize(n, 0.);
        let len = self.output.len();
        let input = InterleavedSlice::new(&self.block, 1, n).unwrap();
        let mut output = InterleavedSlice::new_mut(&mut self.output, 1, len).unwrap();
        match fft.process_into_buffer(&input, &mut output, None) {
            Ok((_, written)) => {
                let skip = self.delay.min(written);
                self.delay -= skip;
                let remaining = self.output_rate as usize * MAX_SESSION_DURATION.as_secs() as usize
                    - self.pcm.len();
                self.pcm.extend(
                    self.output[skip..written]
                        .iter()
                        .take(remaining)
                        .copied()
                        .map(Self::pcm16),
                );
            }
            Err(_) => self.failed = true,
        }
        self.block.clear();
    }

    pub fn push_samples(&mut self, incoming: &[f32]) {
        let remaining = self.rate as usize * MAX_SESSION_DURATION.as_secs() as usize - self.frames;
        for frame in incoming.chunks_exact(self.channels).take(remaining) {
            let sample = frame.iter().sum::<f32>() / self.channels as f32;
            self.frames += 1;
            if let Some(fft) = &self.converter {
                self.block.push(sample);
                if self.block.len() == fft.input_frames_next() {
                    self.convert_block();
                }
            } else {
                self.pcm.push(Self::pcm16(sample));
            }
        }
    }

    pub fn finish(mut self) -> Result<RawAudio, KikuError> {
        self.drain()
    }

    fn drain(&mut self) -> Result<RawAudio, KikuError> {
        let expected = (self.frames as u64 * self.output_rate as u64 / self.rate as u64) as usize;
        // Flush the partial input block and the FFT filter tail.
        // FixedSync::Both has a fixed output delay. One padded block and
        // one block of zeros cover both the remaining samples and the delay.
        for _ in 0..2 {
            if self.pcm.len() >= expected || self.failed {
                break;
            }
            self.convert_block();
        }
        if self.failed || self.pcm.len() < expected {
            return Err(KikuError::AudioCapture(
                "microphone resampling failed".into(),
            ));
        }
        Ok(RawAudio {
            samples: std::mem::take(&mut self.pcm)
                .into_iter()
                .take(expected)
                .map(|s| f32::from(s) / 32768.)
                .collect(),
            sample_rate: self.output_rate,
            channels: 1,
        })
    }
}

/// Live cross-platform microphone capture adapter using `cpal`.
pub struct CpalAudioInput {
    active: Option<ActiveCapture>,
    resample: bool,
}

struct ActiveCapture {
    stream: Stream,
    buffer: Arc<Mutex<CaptureBuffer>>,
}

impl Default for CpalAudioInput {
    fn default() -> Self {
        Self::new()
    }
}

impl CpalAudioInput {
    pub fn new() -> Self {
        Self::with_resampling(true)
    }
    pub fn with_resampling(resample: bool) -> Self {
        Self {
            active: None,
            resample,
        }
    }
}

impl AudioInput for CpalAudioInput {
    fn start_capture(&mut self) -> Result<(), KikuError> {
        if self.active.is_some() {
            return Err(KikuError::AudioCapture(
                "microphone capture already active".to_owned(),
            ));
        }

        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| KikuError::AudioCapture("no default input device found".to_owned()))?;

        let supported_config = device
            .default_input_config()
            .map_err(|e| KikuError::AudioCapture(format!("failed to query mic config: {e}")))?;

        let sample_format = supported_config.sample_format();
        let config: cpal::StreamConfig = supported_config.into();
        let buffer = Arc::new(Mutex::new(CaptureBuffer::new(
            config.sample_rate,
            config.channels,
            self.resample,
        )?));

        let buf_ref = Arc::clone(&buffer);
        let err_fn = |err| {
            eprintln!("[kiku] cpal input stream error: {err}");
        };

        let stream = match sample_format {
            SampleFormat::F32 => device.build_input_stream(
                config,
                move |data: &[f32], _| {
                    if let Ok(mut guard) = buf_ref.lock() {
                        guard.push_samples(data);
                    }
                },
                err_fn,
                None,
            ),
            SampleFormat::I16 => device.build_input_stream(
                config,
                move |data: &[i16], _| {
                    if let Ok(mut guard) = buf_ref.lock() {
                        let converted: Vec<f32> =
                            data.iter().map(|&s| f32::from(s) / 32768.0).collect();
                        guard.push_samples(&converted);
                    }
                },
                err_fn,
                None,
            ),
            SampleFormat::U16 => device.build_input_stream(
                config,
                move |data: &[u16], _| {
                    if let Ok(mut guard) = buf_ref.lock() {
                        let converted: Vec<f32> = data
                            .iter()
                            .map(|&s| (f32::from(s) - 32768.0) / 32768.0)
                            .collect();
                        guard.push_samples(&converted);
                    }
                },
                err_fn,
                None,
            ),
            other => {
                return Err(KikuError::AudioCapture(format!(
                    "unsupported microphone sample format: {other:?}"
                )));
            }
        }
        .map_err(|e| KikuError::AudioCapture(format!("failed to build mic stream: {e}")))?;

        stream
            .play()
            .map_err(|e| KikuError::AudioCapture(format!("failed to start mic stream: {e}")))?;

        self.active = Some(ActiveCapture { stream, buffer });
        Ok(())
    }

    fn discard_capture(&mut self) {
        // Drop the stream and pending PCM without flushing or encoding a tap.
        self.active = None;
    }

    fn stop_capture(&mut self) -> Result<CapturedAudio, KikuError> {
        let active = self.active.take().ok_or_else(|| {
            KikuError::AudioCapture("microphone capture is not active".to_owned())
        })?;
        drop(active.stream);

        let mut guard = active
            .buffer
            .lock()
            .map_err(|_| KikuError::AudioCapture("capture buffer lock poisoned".to_owned()))?;

        guard.drain().map(CapturedAudio::Raw)
    }
}
