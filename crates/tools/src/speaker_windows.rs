// Windows の既定の出力へ、ゲームの 48 kHz ステレオを渡す。
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

pub struct Speaker {
    _stream: cpal::Stream,
    waiting: Arc<Mutex<VecDeque<i16>>>,
}

impl Speaker {
    pub fn open() -> Option<Self> {
        let device = cpal::default_host().default_output_device()?;
        let config = device.default_output_config().ok()?.config();
        let channels = config.channels as usize;
        let waiting = Arc::new(Mutex::new(VecDeque::<i16>::new()));
        let input = waiting.clone();
        let mut phase = 0;
        let stream = device
            .build_output_stream(
                &config,
                move |out: &mut [f32], _| {
                    let mut queue = input.lock().unwrap();
                    for frame in out.chunks_exact_mut(channels) {
                        frame.fill(0.);
                        for (sample, value) in frame.iter_mut().take(2).zip(queue.iter()) {
                            *sample = *value as f32 / 32768.;
                        }
                        phase += 48000;
                        while phase >= config.sample_rate.0 {
                            queue.pop_front();
                            queue.pop_front();
                            phase -= config.sample_rate.0;
                        }
                    }
                },
                |err| eprintln!("{err}"),
                None,
            )
            .ok()?;
        stream.play().ok()?;
        Some(Self { _stream: stream, waiting })
    }

    pub fn wanted(&self, seconds: f32) -> usize {
        ((seconds * 48000.) as usize * 2).saturating_sub(self.waiting.lock().unwrap().len()) & !1
    }

    pub fn latency(&self) -> f32 {
        self.waiting.lock().unwrap().len() as f32 / 96000.
    }

    pub fn push(&self, sound: &[i16]) {
        self.waiting.lock().unwrap().extend(sound);
    }
}
