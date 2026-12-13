// SPDX-License-Identifier: MIT OR Apache-2.0
//! The board over USB HID. Kept thin: finding, opening and reading only; the reconnect
//! logic is [`super::run_device`] and is tested with a fake device.
//!
//! - **Linux:** the hidraw node is found in sysfs and opened **read-only** with std. This
//!   works with the read-only ACL of `tools/sensor/grant-access.sh` (hidapi would open it
//!   read-write). Reads wait for the next report with `poll` and a 200 ms timeout, so a
//!   silent board cannot block the thread; unplugging ends them with an error.
//! - **Windows:** hidapi (native backend), reads with a 200 ms timeout.

use super::{Device, SourceHandle, run_device, spawn};

#[cfg(target_os = "linux")]
pub use imp::find as find_hidraw;

/// Hint when the board is missing.
const NOT_FOUND: &str = "board not found (USB 17b5:0010): is it plugged in?";

/// Opens the board in a background thread and delivers its reports; reconnects after
/// re-plugging. See the [module docs](super) for the events.
///
/// # Panics
/// If the operating system cannot start a thread.
#[must_use]
pub fn spawn_hid() -> SourceHandle {
    spawn("hid", |ctx| {
        run_device(ctx, imp::opener(), super::RETRY_EVERY);
    })
}

#[cfg(target_os = "linux")]
mod imp {
    use std::fs::File;
    use std::io::{ErrorKind, Read};
    use std::path::{Path, PathBuf};

    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use rustix::io::Errno;

    use super::{Device, NOT_FOUND};
    use crate::source::{NO_PERMISSION, PRODUCT_ID, VENDOR_ID};

    const SYS_HIDRAW: &str = "/sys/class/hidraw";

    /// Longest wait for a report, so a stop request is noticed even if the board is silent.
    const READ_TIMEOUT: Timespec = Timespec {
        tv_sec: 0,
        tv_nsec: 200_000_000,
    };

    /// Sort key of `hidrawN`: by number, so `hidraw2` comes before `hidraw10`.
    fn node_order(name: &std::ffi::OsStr) -> (Option<u32>, std::ffi::OsString) {
        let n = name
            .to_str()
            .and_then(|s| s.strip_prefix("hidraw"))
            .and_then(|s| s.parse().ok());
        (n, name.to_owned())
    }

    /// The hidraw node of the board (`/dev/hidrawN`), found in `sys` (normally
    /// `/sys/class/hidraw`, a copy in tests). The node itself may not exist, e.g. in a
    /// container. Linux only.
    #[must_use]
    pub fn find(sys: &Path) -> Option<PathBuf> {
        let id = format!("HID_ID=0003:{VENDOR_ID:08X}:{PRODUCT_ID:08X}");
        let mut names: Vec<_> = std::fs::read_dir(sys)
            .ok()?
            .filter_map(|e| e.ok().map(|e| e.file_name()))
            .collect();
        names.sort_by_key(|n| node_order(n));
        names.into_iter().find_map(|name| {
            let uevent = std::fs::read_to_string(sys.join(&name).join("device/uevent")).ok()?;
            uevent
                .lines()
                .any(|l| l.trim().eq_ignore_ascii_case(&id))
                .then(|| Path::new("/dev").join(name))
        })
    }

    /// A reason for people when `node` cannot be opened.
    pub(super) fn open_error(node: &Path, e: &std::io::Error) -> String {
        if e.kind() == ErrorKind::PermissionDenied {
            format!(
                "{NO_PERMISSION} {}: run `discgym system install` once (installs the udev rule \
                 70-mft-challenge-disc.rules). Temporary alternative from the source tree: \
                 tools/sensor/grant-access.sh (again after every re-plug)",
                node.display()
            )
        } else {
            format!("cannot open {}: {e}", node.display())
        }
    }

    pub(super) struct Hidraw {
        node: PathBuf,
        file: File,
    }

    impl Device for Hidraw {
        fn description(&self) -> String {
            format!("hidraw {}", self.node.display())
        }

        fn read(&mut self, buf: &mut [u8]) -> Result<usize, String> {
            read_with_timeout(&self.file, buf)
        }
    }

    /// Waits up to [`READ_TIMEOUT`] for data, then reads once. `Ok(0)` on timeout or when a
    /// signal interrupts the wait; an interrupted read is retried.
    pub(super) fn read_with_timeout(mut file: &File, buf: &mut [u8]) -> Result<usize, String> {
        let mut fds = [PollFd::new(&file, PollFlags::IN)];
        match poll(&mut fds, Some(&READ_TIMEOUT)) {
            Ok(0) | Err(Errno::INTR) => return Ok(0),
            Ok(_) => {} // readable, or an error/hang-up that the read reports
            Err(e) => return Err(format!("board lost: {e}")),
        }
        loop {
            return match file.read(buf) {
                Ok(0) => Err("board lost: end of file".into()),
                Ok(n) => Ok(n),
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => Err(format!("board lost: {e}")),
            };
        }
    }

    pub(super) fn opener() -> impl FnMut() -> Result<Hidraw, String> {
        || {
            let node = find(Path::new(SYS_HIDRAW)).ok_or_else(|| NOT_FOUND.to_owned())?;
            let file = File::open(&node).map_err(|e| open_error(&node, &e))?;
            Ok(Hidraw { node, file })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn finds_the_board_in_sysfs() {
            let sys = std::env::temp_dir().join(format!("discgym-sysfs-{}", std::process::id()));
            for (name, id) in [
                ("hidraw0", "0003:0000046D:0000C52B"),
                ("hidraw7", "0003:000017B5:00000010"),
                ("hidraw9", "0003:000017B5:00000010"),
            ] {
                std::fs::create_dir_all(sys.join(name).join("device")).unwrap();
                std::fs::write(
                    sys.join(name).join("device/uevent"),
                    format!("DRIVER=hid-generic\nHID_ID={id}\nHID_NAME=x\n"),
                )
                .unwrap();
            }
            let found = find(&sys);
            std::fs::remove_dir_all(&sys).unwrap();
            assert_eq!(found, Some(PathBuf::from("/dev/hidraw7")));
            assert_eq!(find(&sys), None);
        }

        #[test]
        fn hidraw_nodes_are_ordered_by_number() {
            let mut names: Vec<std::ffi::OsString> = ["hidraw10", "hidraw2", "other", "hidraw1"]
                .map(Into::into)
                .into();
            names.sort_by_key(|n| node_order(n));
            assert_eq!(names, ["other", "hidraw1", "hidraw2", "hidraw10"]);
        }

        #[test]
        fn read_times_out_on_a_silent_device_and_reports_the_end() {
            use std::io::Write;
            let (reader, mut writer) = std::io::pipe().unwrap();
            let file = File::from(std::os::fd::OwnedFd::from(reader));
            let mut buf = [0u8; 65];
            // silent: returns after the timeout instead of blocking
            let t = std::time::Instant::now();
            assert_eq!(read_with_timeout(&file, &mut buf), Ok(0));
            assert!(t.elapsed() >= std::time::Duration::from_millis(150));
            writer.write_all(&[7; 64]).unwrap();
            assert_eq!(read_with_timeout(&file, &mut buf), Ok(64));
            drop(writer);
            assert_eq!(
                read_with_timeout(&file, &mut buf),
                Err("board lost: end of file".into())
            );
        }

        #[test]
        fn permission_error_names_the_fix() {
            let e = std::io::Error::from(ErrorKind::PermissionDenied);
            let msg = open_error(Path::new("/dev/hidraw7"), &e);
            assert!(msg.contains("/dev/hidraw7"));
            assert!(msg.contains("discgym system install"));
            assert!(msg.contains("tools/sensor/grant-access.sh"));
            assert!(crate::source::is_permission_error(&msg));
            let other = open_error(Path::new("/dev/hidraw7"), &ErrorKind::NotFound.into());
            assert!(!crate::source::is_permission_error(&other));
        }
    }
}

#[cfg(windows)]
mod imp {
    use hidapi::{HidApi, HidDevice};

    use super::{Device, NOT_FOUND};
    use crate::source::{PRODUCT_ID, VENDOR_ID};

    /// Read timeout, so a stop request is noticed even if no report arrives.
    const READ_TIMEOUT_MS: i32 = 200;

    pub(super) struct Board {
        path: String,
        dev: HidDevice,
    }

    impl Device for Board {
        fn description(&self) -> String {
            format!("HID {}", self.path)
        }

        fn read(&mut self, buf: &mut [u8]) -> Result<usize, String> {
            self.dev
                .read_timeout(buf, READ_TIMEOUT_MS)
                .map_err(|e| format!("board lost: {e}"))
        }
    }

    pub(super) fn opener() -> impl FnMut() -> Result<Board, String> {
        let mut api: Option<HidApi> = None;
        move || {
            let api = match &mut api {
                Some(api) => {
                    api.refresh_devices().map_err(|e| format!("HID: {e}"))?;
                    api
                }
                None => api.insert(HidApi::new().map_err(|e| format!("HID: {e}"))?),
            };
            let info = api
                .device_list()
                .find(|d| d.vendor_id() == VENDOR_ID && d.product_id() == PRODUCT_ID)
                .ok_or_else(|| NOT_FOUND.to_owned())?;
            let path = info.path().to_string_lossy().into_owned();
            let dev = info
                .open_device(api)
                .map_err(|e| format!("cannot open the board: {e}"))?;
            Ok(Board { path, dev })
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod imp {
    use super::Device;

    pub(super) enum Unsupported {}

    impl Device for Unsupported {
        fn description(&self) -> String {
            match *self {}
        }
        fn read(&mut self, _: &mut [u8]) -> Result<usize, String> {
            match *self {}
        }
    }

    pub(super) fn opener() -> impl FnMut() -> Result<Unsupported, String> {
        || Err("reading the board is only supported on Linux and Windows".into())
    }
}
