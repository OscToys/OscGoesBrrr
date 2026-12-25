//! Keep a single native window across installed and portable launches.
//! The primary holds the instance until its workers have stopped.
use std::{io, path::Path};

pub use platform::Instance;

#[cfg(windows)]
mod platform {
    use super::*;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::ptr;
    use windows_sys::Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, WAIT_OBJECT_0},
        System::Threading::{CreateEventW, SetEvent, WaitForSingleObject},
    };

    pub struct Instance(OwnedHandle);

    impl Instance {
        pub fn acquire(directory: &Path) -> io::Result<Option<Self>> {
            // A named auto-reset event is both the instance guard and the
            // wakeup signal. Concurrent launches coalesce into one request.
            let key = directory.to_string_lossy().replace('\\', "/");
            let name = format!(r"Local\OscGoesBrrr.Native.{key}");
            let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
            // SAFETY: the name is NUL terminated. Each successful call gives
            // us one handle, closed by OwnedHandle even on the secondary path.
            unsafe {
                let raw = CreateEventW(ptr::null(), 0, 0, wide.as_ptr());
                if raw.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let exists = GetLastError() == ERROR_ALREADY_EXISTS;
                let event = OwnedHandle::from_raw_handle(raw);
                if !exists {
                    return Ok(Some(Self(event)));
                }
                if SetEvent(event.as_raw_handle()) == 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(None)
            }
        }

        pub fn focus_requested(&self) -> bool {
            // SAFETY: the event stays open through this nonblocking wait.
            unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) == WAIT_OBJECT_0 }
        }
    }
}

#[cfg(unix)]
mod platform {
    use super::*;
    use std::{
        fs,
        os::unix::{
            fs::{FileTypeExt, MetadataExt},
            net::{UnixListener, UnixStream},
        },
        path::PathBuf,
    };

    pub struct Instance {
        listener: UnixListener,
        path: PathBuf,
        identity: (u64, u64),
    }

    fn socket_identity(path: &Path) -> io::Result<(u64, u64)> {
        let meta = fs::symlink_metadata(path)?;
        if !meta.file_type().is_socket() {
            return Err(io::Error::other("OGB instance path is not a socket"));
        }
        Ok((meta.dev(), meta.ino()))
    }

    impl Instance {
        pub fn acquire(directory: &Path) -> io::Result<Option<Self>> {
            fs::create_dir_all(directory)?;
            let path = directory.join("ogb-native.sock");
            let listener = match UnixListener::bind(&path) {
                Ok(listener) => listener,
                Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
                    let previous = socket_identity(&path)?;
                    match UnixStream::connect(&path) {
                        Ok(_) => return Ok(None),
                        Err(e)
                            if e.kind() == io::ErrorKind::ConnectionRefused
                                && socket_identity(&path)? == previous =>
                        {
                            // Only unlink a dead socket left behind by a crash.
                            fs::remove_file(&path)?;
                        }
                        Err(e) => return Err(e),
                    }
                    UnixListener::bind(&path)?
                }
                Err(e) => return Err(e),
            };
            listener.set_nonblocking(true)?;
            let identity = socket_identity(&path)?;
            Ok(Some(Self {
                listener,
                path,
                identity,
            }))
        }

        pub fn focus_requested(&self) -> bool {
            self.listener.accept().is_ok()
        }
    }

    impl Drop for Instance {
        fn drop(&mut self) {
            if socket_identity(&self.path).ok() == Some(self.identity) {
                let _ = fs::remove_file(&self.path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_process_requests_focus_and_shutdown_allows_relaunch() {
        const CHILD_DIR: &str = "OGB_TEST_SECOND_LAUNCH";
        if let Some(path) = std::env::var_os(CHILD_DIR) {
            assert!(Instance::acquire(Path::new(&path)).unwrap().is_none());
            return;
        }

        let dir = tempfile::tempdir().unwrap();
        let first = Instance::acquire(dir.path()).unwrap().unwrap();
        assert!(!first.focus_requested());
        // Exercise the actual process boundary without starting device workers.
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            child.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        }
        let result = child
            .arg("--exact")
            .arg("instance::tests::second_process_requests_focus_and_shutdown_allows_relaunch")
            .env(CHILD_DIR, dir.path())
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        assert!(first.focus_requested());
        assert!(!first.focus_requested());
        drop(first);
        assert!(Instance::acquire(dir.path()).unwrap().is_some());
    }

    #[cfg(unix)]
    #[test]
    fn stale_socket_is_recovered_but_unrelated_files_are_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ogb-native.sock");
        drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
        let instance = Instance::acquire(dir.path()).unwrap().unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, "keep").unwrap();
        drop(instance);
        assert!(Instance::acquire(dir.path()).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "keep");
    }
}
