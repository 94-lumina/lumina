//! The volume mixer of Windows, over every output: a game need not play on the usual one.

use windows::{
    core::{Interface, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HWND},
        Media::Audio::{
            eRender, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2,
            IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
            },
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::WindowsAndMessaging::GetWindowThreadProcessId,
    },
};

use crate::{Game, Mixer, Session};

/// To be used from one thread only.
#[derive(Default)]
pub struct WindowsMixer;

pub struct WindowsSession {
    id: String,
    control: IAudioSessionControl2,
    volume: ISimpleAudioVolume,
}

impl Session for WindowsSession {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn volume(&self) -> Option<f32> {
        // SAFETY: COM calls on interfaces that are held.
        unsafe {
            if self.control.GetState().ok()? == AudioSessionStateExpired {
                return None;
            }
            self.volume.GetMasterVolume().ok()
        }
    }

    fn set_volume(&self, volume: f32) {
        // SAFETY: as above; no event context is given. A program that just left is no error.
        let _ = unsafe {
            self.volume
                .SetMasterVolume(volume.clamp(0.0, 1.0), std::ptr::null())
        };
    }
}

impl Mixer for WindowsMixer {
    type Session = WindowsSession;

    fn sessions(&mut self, game: &Game) -> Vec<WindowsSession> {
        // Without audio there is nothing to lower.
        sessions(game).unwrap_or_default()
    }
}

/// The sessions of the window's process, and of others of the same program: some play their
/// sound from a process without a window.
fn sessions(game: &Game) -> windows::core::Result<Vec<WindowsSession>> {
    let mut owner = 0;
    if game.window != 0 {
        // SAFETY: any value is accepted as a window; `owner` outlives the call.
        unsafe { GetWindowThreadProcessId(HWND(game.window as *mut _), Some(&mut owner)) };
    }
    let mut found = Vec::new();
    // SAFETY: COM is set up on this thread first (an error only says it already was, in another
    // way, which serves as well); every pointer handed over is owned here.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let outputs = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for output in 0..outputs.GetCount()? {
            let manager: IAudioSessionManager2 =
                outputs.Item(output)?.Activate(CLSCTX_ALL, None)?;
            let listed = manager.GetSessionEnumerator()?;
            for index in 0..listed.GetCount()? {
                let control: IAudioSessionControl2 = listed.GetSession(index)?.cast()?;
                // The system's own sounds have no one process.
                let Ok(id) = control.GetProcessId() else {
                    continue;
                };
                if id == 0 || id == std::process::id() {
                    continue;
                }
                let same = !game.program.is_empty()
                    && program(id).is_some_and(|name| name.eq_ignore_ascii_case(&game.program));
                if id == owner || same {
                    let volume = control.cast()?;
                    let named = control.GetSessionIdentifier()?;
                    let id = named.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(named.0 as *const _));
                    found.push(WindowsSession {
                        id,
                        control,
                        volume,
                    });
                }
            }
        }
    }
    Ok(found)
}

/// The file name of a process's program.
fn program(id: u32) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: the buffer is as long as is said; the handle is closed.
    let asked = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let asked = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(process);
        asked
    };
    asked.ok()?;
    let path = String::from_utf16_lossy(&buffer[..length as usize]);
    path.rsplit('\\').next().map(str::to_string)
}
