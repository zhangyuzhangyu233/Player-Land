//! In-process Windows dictation shared by Player Land and its optional voice CLI.
pub mod capture;
#[cfg(windows)]
mod pcm_stream;
pub mod offline;
#[cfg(windows)]
pub mod tags;
