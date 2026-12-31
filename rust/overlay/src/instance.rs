//! One running app: a second start tells the first, and ends.

use std::{mem::size_of, thread};

use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{
            CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, HANDLE,
            WAIT_OBJECT_0,
        },
        Security::{
            Authorization::{
                ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
            },
            PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
        },
        System::Threading::{CreateEventW, SetEvent, WaitForSingleObject, INFINITE},
        UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY},
    },
};

/// Lets every start by the user at the desk open the event, one without administrator
/// rights too when the holder has them.
fn open_to_the_user() -> Option<SECURITY_ATTRIBUTES> {
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the text ends in a zero. The descriptor is kept until the program ends.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:(A;;GA;;;IU)"),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
    }
    .ok()?;
    Some(SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: false.into(),
    })
}

/// True if no other holds `name`, which is then held until the program ends, and `again`
/// is called whenever another asks for it. False if another holds it; that one is told.
pub fn claim(name: &str, again: impl Fn() + Send + 'static) -> bool {
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let open = open_to_the_user();
    let open = open.as_ref().map(std::ptr::from_ref);
    // SAFETY: `name` ends in a zero; it and the attributes outlive the call.
    let made = unsafe { CreateEventW(open, false, false, PCWSTR(name.as_ptr())) };
    // SAFETY: no arguments; read before anything else can set it.
    let there = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let event = match made {
        Ok(event) => event,
        // It is there and closed to us: another holds it.
        Err(error) if error.code() == ERROR_ACCESS_DENIED.to_hresult() => return false,
        // Without the event two copies may run, which beats running none.
        Err(_) => return true,
    };
    if there {
        // SAFETY: `event` was just opened and is closed once. The other app may only come
        // to the front if this one, started by the user, lets it.
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = SetEvent(event);
            let _ = CloseHandle(event);
        }
        return false;
    }
    // A handle is not `Send`; it is kept open until the program ends.
    let event = event.0 as isize;
    thread::spawn(move || {
        let event = HANDLE(event as *mut _);
        // SAFETY: the handle is never closed.
        while unsafe { WaitForSingleObject(event, INFINITE) } == WAIT_OBJECT_0 {
            again();
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use super::*;

    /// As with an app running as administrator: its event is there but may not be opened.
    #[test]
    fn a_holder_that_may_not_be_reached_still_refuses_a_second_start() {
        let name = format!("Local\\lumina-closed-{}", std::process::id());
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the text ends in a zero; the descriptor is left until the process ends.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                windows::core::w!("D:(D;;GA;;;WD)"),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .unwrap();
        let closed = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        // SAFETY: both pointers outlive the call; the handle is kept open for the test.
        let held =
            unsafe { CreateEventW(Some(&closed), false, false, PCWSTR(wide.as_ptr())) }.unwrap();
        assert!(!claim(&name, || {}));
        // SAFETY: opened above, closed once.
        unsafe { CloseHandle(held) }.unwrap();
    }

    #[test]
    fn a_second_claim_is_refused_and_tells_the_first_each_time() {
        let name = format!("Local\\lumina-test-{}", std::process::id());
        let (send, told) = mpsc::channel();
        assert!(claim(&name, move || {
            let _ = send.send(());
        }));
        for _ in 0..2 {
            assert!(!claim(&name, || {}));
            assert!(told.recv_timeout(Duration::from_secs(5)).is_ok());
        }
        assert!(told.recv_timeout(Duration::from_millis(200)).is_err());
    }
}
