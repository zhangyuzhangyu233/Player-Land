//! Windows desktop property handlers expose music tags even for opaque filenames.
use std::path::Path;
use windows::{
    Win32::{
        Foundation::{PROPERTYKEY, RPC_E_CHANGED_MODE},
        Storage::EnhancedStorage::{PKEY_Music_Artist, PKEY_Title},
        System::Com::{
            StructuredStorage::{PropVariantClear, PropVariantToStringAlloc},
            *,
        },
        UI::Shell::PropertiesSystem::*,
    },
    core::HSTRING,
};

fn property(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    unsafe {
        let mut value = store.GetValue(key).ok()?;
        let text = PropVariantToStringAlloc(&value);
        let _ = PropVariantClear(&mut value);
        let ptr = text.ok()?;
        if ptr.is_null() {
            return None;
        }
        let result = ptr.to_string();
        CoTaskMemFree(Some(ptr.0.cast()));
        result.ok().filter(|v| !v.trim().is_empty())
    }
}

/// Reusable COM apartment guard so batch tag reads initialize COM once per worker thread
/// instead of tearing down and re-initializing the MTA on every file.
pub struct Reader {
    should_uninit: bool,
    usable: bool,
}

impl Reader {
    pub fn new() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Self {
                should_uninit: true,
                usable: true,
            }
        } else if hr == RPC_E_CHANGED_MODE {
            // Thread is already initialized (e.g. STA); property handlers still work without uninit.
            Self {
                should_uninit: false,
                usable: true,
            }
        } else {
            Self {
                should_uninit: false,
                usable: false,
            }
        }
    }

    pub fn read(&self, path: &Path) -> Option<(Option<String>, Option<String>)> {
        if !self.usable {
            return None;
        }
        unsafe {
            SHGetPropertyStoreFromParsingName::<_, _, IPropertyStore>(
                &HSTRING::from(path.as_os_str()),
                None,
                GPS_HANDLERPROPERTIESONLY,
            )
            .ok()
            .map(|store| {
                (
                    property(&store, &PKEY_Title),
                    property(&store, &PKEY_Music_Artist),
                )
            })
        }
    }
}

impl Default for Reader {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

/// Missing tags, unsupported formats and unavailable property handlers all use the filename.
pub fn read(path: &Path) -> Option<(Option<String>, Option<String>)> {
    Reader::new().read(path)
}
