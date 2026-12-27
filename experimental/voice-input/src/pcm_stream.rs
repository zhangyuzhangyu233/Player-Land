//! SAPI reads on its own thread. Preserve the WinMM buffer order across short reads
//! while keeping memory bounded via sliding-window compaction.
use std::{
    ffi::c_void,
    sync::{Mutex, mpsc::Receiver},
};
use windows::{
    Win32::{
        Foundation::*,
        Media::{
            Audio::WAVEFORMATEX,
            Speech::{ISpStream, SpStream},
        },
        System::Com::*,
    },
    core::*,
};

// SPDFID_WaveFormatEx from sapi.h
const FORMAT: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);
const COMPACT_THRESHOLD: usize = 65_536;
const LOOKBACK_BYTES: usize = 16_384;

struct Cursor {
    input: Receiver<Vec<u8>>,
    data: Vec<u8>,
    /// Logical byte offset of `data[0]` from the beginning of the stream.
    base: usize,
    /// Read position relative to `data[0]`.
    pos: usize,
}

impl Cursor {
    fn new(input: Receiver<Vec<u8>>) -> Self {
        Self {
            input,
            data: Vec::with_capacity(COMPACT_THRESHOLD),
            base: 0,
            pos: 0,
        }
    }

    fn logical_pos(&self) -> usize {
        self.base + self.pos
    }

    fn logical_len(&self) -> usize {
        self.base + self.data.len()
    }

    fn compact(&mut self) {
        if self.pos >= COMPACT_THRESHOLD {
            let drop_n = self.pos.saturating_sub(LOOKBACK_BYTES);
            if drop_n > 0 {
                self.data.drain(..drop_n);
                self.base += drop_n;
                self.pos -= drop_n;
            }
        }
    }

    fn read(&mut self, dst: &mut [u8]) -> usize {
        // A short read tells SAPI this is EOF. Do not signal EOF at a 25 ms mic packet boundary.
        while self.data.len() - self.pos < dst.len() {
            let Ok(chunk) = self.input.recv() else { break };
            self.data.extend_from_slice(&chunk);
        }
        let n = dst.len().min(self.data.len() - self.pos);
        dst[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        self.compact();
        n
    }

    fn seek(&mut self, delta: i64, origin: STREAM_SEEK) -> Result<u64> {
        let anchor = match origin {
            STREAM_SEEK_SET => 0_i64,
            STREAM_SEEK_CUR => self.logical_pos() as i64,
            STREAM_SEEK_END => self.logical_len() as i64,
            _ => return Err(STG_E_INVALIDFUNCTION.into()),
        };
        let to = anchor
            .checked_add(delta)
            .filter(|&n| n >= self.base as i64 && n <= self.logical_len() as i64)
            .ok_or(STG_E_INVALIDFUNCTION)? as usize;
        self.pos = to - self.base;
        Ok(to as u64)
    }
}

#[implement(IStream)]
struct PcmStream(Mutex<Cursor>);

impl ISequentialStream_Impl for PcmStream_Impl {
    fn Read(&self, buf: *mut c_void, len: u32, read: *mut u32) -> HRESULT {
        if !read.is_null() {
            unsafe { read.write(0) };
        }
        if len == 0 {
            return S_OK;
        }
        if buf.is_null() {
            return E_POINTER;
        }
        let Ok(mut audio) = self.0.lock() else {
            return E_FAIL;
        };
        // ISequentialStream::Read lends a writable buffer of len bytes for the call.
        let dst = unsafe { std::slice::from_raw_parts_mut(buf.cast(), len as usize) };
        let n = audio.read(dst);
        if !read.is_null() {
            unsafe { read.write(n as u32) };
        }
        if n == dst.len() { S_OK } else { S_FALSE }
    }
    fn Write(&self, _: *const c_void, _: u32, _: *mut u32) -> HRESULT {
        STG_E_ACCESSDENIED
    }
}

impl IStream_Impl for PcmStream_Impl {
    fn Seek(&self, delta: i64, origin: STREAM_SEEK, pos: *mut u64) -> Result<()> {
        let mut audio = self.0.lock().map_err(|_| E_FAIL)?;
        let to = audio.seek(delta, origin)?;
        if !pos.is_null() {
            unsafe { pos.write(to) };
        }
        Ok(())
    }
    fn Stat(&self, stat: *mut STATSTG, _: &STATFLAG) -> Result<()> {
        if stat.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            stat.write(STATSTG {
                r#type: STGTY_STREAM.0 as u32,
                cbSize: crate::capture::MAX_PCM_BYTES as u64,
                ..Default::default()
            });
        }
        Ok(())
    }
    fn SetSize(&self, _: u64) -> Result<()> {
        Err(STG_E_ACCESSDENIED.into())
    }
    fn CopyTo(&self, _: Ref<IStream>, _: u64, _: *mut u64, _: *mut u64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Commit(&self, _: &STGC) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Revert(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn LockRegion(&self, _: u64, _: u64, _: &LOCKTYPE) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn UnlockRegion(&self, _: u64, _: u64, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Clone(&self) -> Result<IStream> {
        Err(E_NOTIMPL.into())
    }
}

pub fn stream(input: Receiver<Vec<u8>>) -> Result<ISpStream> {
    let base: IStream = PcmStream(Mutex::new(Cursor::new(input))).into();
    let format = WAVEFORMATEX {
        wFormatTag: 1,
        nChannels: 1,
        nSamplesPerSec: crate::capture::SAMPLE_RATE,
        nAvgBytesPerSec: crate::capture::BYTES_PER_SEC as u32,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    unsafe {
        let stream: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_INPROC_SERVER)?;
        stream.SetBaseStream(&base, &FORMAT, &format)?;
        Ok(stream)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn cursor_compacts_history_while_preserving_logical_seek_and_order() {
        let (tx, rx) = mpsc::channel();
        for i in 0..120u8 {
            tx.send(vec![i; 1024]).unwrap();
        }
        drop(tx);

        let mut cursor = Cursor::new(rx);
        let mut buf = vec![0u8; 4096];
        let mut total = 0usize;
        loop {
            let n = cursor.read(&mut buf);
            if n == 0 {
                break;
            }
            for (offset, &b) in buf[..n].iter().enumerate() {
                let expected = ((total + offset) / 1024) as u8;
                assert_eq!(b, expected);
            }
            total += n;
            assert!(
                cursor.data.len() <= COMPACT_THRESHOLD + 8192,
                "stream buffer must stay bounded, got {}",
                cursor.data.len()
            );
        }
        assert_eq!(total, 120 * 1024);
        assert_eq!(cursor.seek(0, STREAM_SEEK_CUR).unwrap(), 120 * 1024);
        let back = cursor.seek(-512, STREAM_SEEK_CUR).unwrap();
        assert_eq!(back, 120 * 1024 - 512);
    }
}
