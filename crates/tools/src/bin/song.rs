// mp3 を、48kHz・2ch・16bit の WAV にする（読み込みの間に流す曲）
//   song <曲.mp3> <出力.wav>
use std::fs::File;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

const RATE: u32 = 48000;
const CHANNELS: usize = 2;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [source, out] = &args[..] else { return Err("song <曲.mp3> <出力.wav>".into()) };
    let fail = |error: Error| format!("{source}: {error}");
    let file = File::open(source).map_err(|error| format!("{source}: {error}"))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    // 曲の頭と終わりに、符号化で足された無音を入れない
    let options = FormatOptions { enable_gapless: true, ..Default::default() };
    let mut format = symphonia::default::get_probe().format(&hint, stream, &options, &MetadataOptions::default()).map_err(fail)?.format;
    let track = format.default_track().ok_or_else(|| format!("{source}: no audio"))?;
    let (id, params) = (track.id, track.codec_params.clone());
    if params.sample_rate != Some(RATE) || params.channels.map(|channels| channels.count()) != Some(CHANNELS) {
        return Err(format!("{source}: must be {RATE} Hz, {CHANNELS} channels"));
    }
    let mut decoder = symphonia::default::get_codecs().make(&params, &DecoderOptions::default()).map_err(fail)?;
    let mut samples = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(Error::IoError(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(error) => return Err(fail(error)),
        };
        if packet.track_id() != id {
            continue;
        }
        let decoded = decoder.decode(&packet).map_err(fail)?;
        let mut buffer = SampleBuffer::<i16>::new(decoded.capacity() as u64, *decoded.spec());
        buffer.copy_interleaved_ref(decoded);
        samples.extend_from_slice(buffer.samples());
    }

    let size = samples.len() as u32 * 2;
    let mut wav = Vec::with_capacity(44 + size as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + size).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&(CHANNELS as u16).to_le_bytes());
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * CHANNELS as u32 * 2).to_le_bytes());
    wav.extend_from_slice(&(CHANNELS as u16 * 2).to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&size.to_le_bytes());
    samples.iter().for_each(|sample| wav.extend_from_slice(&sample.to_le_bytes()));
    std::fs::write(out, wav).map_err(|error| format!("{out}: {error}"))
}
