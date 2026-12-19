// Mac の音の出口（AudioToolbox）。48kHz・16bit・左右の順に並ぶ音を鳴らす
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::Mutex;

const RATE: usize = 48_000;
const PART: u32 = 512 * 4; // 1 回に機器へ渡す量（byte）

#[repr(C)]
struct Format {
    rate: f64,
    format: u32,
    flags: u32,
    packet_bytes: u32,
    packet_frames: u32,
    frame_bytes: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}

#[repr(C)]
struct Buffer {
    capacity: u32,
    data: *mut c_void,
    size: u32,
    user: *mut c_void,
    packet_capacity: u32,
    packets: *const c_void,
    packet_count: u32,
}

type Callback = extern "C" fn(*mut c_void, *mut c_void, *mut Buffer);

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioQueueNewOutput(format: *const Format, callback: Callback, user: *mut c_void, run_loop: *const c_void, mode: *const c_void, flags: u32, queue: *mut *mut c_void) -> i32;
    fn AudioQueueAllocateBuffer(queue: *mut c_void, size: u32, buffer: *mut *mut Buffer) -> i32;
    fn AudioQueueEnqueueBuffer(queue: *mut c_void, buffer: *mut Buffer, count: u32, packets: *const c_void) -> i32;
    fn AudioQueueStart(queue: *mut c_void, time: *const c_void) -> i32;
}

static WAITING: Mutex<VecDeque<i16>> = Mutex::new(VecDeque::new());

// 機器が次の音を欲しがった。足りない分は無音にする
extern "C" fn fill(_: *mut c_void, queue: *mut c_void, buffer: *mut Buffer) {
    unsafe {
        let out = std::slice::from_raw_parts_mut((*buffer).data as *mut i16, PART as usize / 2);
        let mut waiting = WAITING.lock().unwrap();
        out.iter_mut().for_each(|sample| *sample = waiting.pop_front().unwrap_or(0));
        (*buffer).size = PART;
        AudioQueueEnqueueBuffer(queue, buffer, 0, std::ptr::null());
    }
}

pub struct Speaker;

impl Speaker {
    pub fn open() -> Option<Speaker> {
        let format = Format { rate: RATE as f64, format: u32::from_be_bytes(*b"lpcm"), flags: 4 | 8, packet_bytes: 4, packet_frames: 1, frame_bytes: 4, channels: 2, bits: 16, reserved: 0 };
        unsafe {
            let mut queue = std::ptr::null_mut();
            if AudioQueueNewOutput(&format, fill, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), 0, &mut queue) != 0 {
                return None;
            }
            for _ in 0..3 {
                let mut buffer = std::ptr::null_mut();
                if AudioQueueAllocateBuffer(queue, PART, &mut buffer) != 0 {
                    return None;
                }
                fill(std::ptr::null_mut(), queue, buffer);
            }
            (AudioQueueStart(queue, std::ptr::null()) == 0).then_some(Speaker)
        }
    }

    // seconds 先までの音を持っておくのに、足りない量（左右で 2）
    pub fn wanted(&self, seconds: f32) -> usize {
        ((seconds * RATE as f32) as usize * 2).saturating_sub(WAITING.lock().unwrap().len()) & !1
    }

    // 渡した音が鳴るまでの秒数。待っている分と、機器に渡した 3 つの部分
    pub fn latency(&self) -> f32 {
        (WAITING.lock().unwrap().len() / 2 + 3 * PART as usize / 4) as f32 / RATE as f32
    }

    pub fn push(&self, sound: &[i16]) {
        WAITING.lock().unwrap().extend(sound);
    }
}
