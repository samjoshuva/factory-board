//! What differs between operating systems when starting and stopping programs.

use std::ffi::{OsStr, OsString};
use std::process::{Child, Command};

/// The file to start for `name`. Windows' `Command` only finds `.exe` files by name, while tools
/// installed by npm are `.cmd` files, and `sh` comes with Git for Windows, off the `PATH`.
pub fn program(name: impl AsRef<OsStr>) -> OsString {
    let name = name.as_ref();
    #[cfg(windows)]
    if let Some(found) = find(name) {
        return found.into_os_string();
    }
    name.to_os_string()
}

/// Whether `name` is a program on the `PATH`. Starts nothing.
pub fn installed(name: &str) -> bool {
    #[cfg(windows)]
    return find(OsStr::new(name)).is_some();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::var_os("PATH").unwrap_or_default();
        let runs = |p: std::path::PathBuf| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
        std::env::split_paths(&path).any(|dir| runs(dir.join(name)))
    }
}

#[cfg(windows)]
fn find(name: &OsStr) -> Option<std::path::PathBuf> {
    let name = name.to_str()?;
    if name.contains(['/', '\\']) {
        return None;
    }
    let path = std::env::var_os("PATH")?;
    let on_path = |file: &str| std::env::split_paths(&path).map(|d| d.join(file)).find(|p| p.is_file());
    let found = ["exe", "cmd", "bat"].iter().find_map(|end| on_path(&format!("{name}.{end}")));
    found.or_else(|| {
        // `Git\cmd\git.exe` is on the PATH; its shell is `Git\bin\sh.exe`.
        let shell = on_path("git.exe")?.parent()?.parent()?.join("bin").join(format!("{name}.exe"));
        (name == "sh" && shell.is_file()).then_some(shell)
    })
}

/// Start the process apart from the board, so it can be stopped with all it starts.
pub fn own_group(command: &mut Command) -> &mut Command {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};
        std::os::windows::process::CommandExt::creation_flags(command, CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    }
    command
}

/// A child started with [`own_group`], and everything it starts: its process group on Unix, a
/// job object on Windows.
pub struct Group {
    #[cfg(unix)]
    leader: u32,
    #[cfg(windows)]
    job: isize,
}

impl Group {
    /// On Windows, a process the child started before this call is not in the job.
    pub fn of(child: &Child) -> Group {
        #[cfg(unix)]
        return Group { leader: child.id() };
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW};
            // SAFETY: no name or attributes are passed, and the child's handle is open.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                AssignProcessToJobObject(job, child.as_raw_handle() as _);
                Group { job: job as isize }
            }
        }
    }

    /// Kill every process in the group.
    pub fn kill(&self) {
        // A system call, not the `kill` program: the one on Linux reads a negative group number as
        // an option, and the group lives on. 0 and 1 would name our own group and every process.
        #[cfg(unix)]
        if let Ok(leader @ 2..) = i32::try_from(self.leader) {
            // SAFETY: takes two numbers and touches no memory of ours.
            unsafe { libc::kill(-leader, libc::SIGKILL) };
        }
        // SAFETY: the job handle is ours until drop.
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::System::JobObjects::TerminateJobObject(self.job as _, 1);
        }
    }
}

#[cfg(windows)]
impl Drop for Group {
    fn drop(&mut self) {
        // SAFETY: closed once. Closing does not stop what is in the job.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.job as _) };
    }
}

/// The local time's distance from UTC, in seconds.
#[cfg(windows)]
pub fn utc_offset_secs() -> i64 {
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    // SAFETY: the struct is plain data, filled by the call.
    let (zone, which) = unsafe {
        let mut zone: TIME_ZONE_INFORMATION = std::mem::zeroed();
        let which = GetTimeZoneInformation(&mut zone);
        (zone, which)
    };
    // 2 is daylight saving time. A bias is minutes to add to local time to get UTC.
    let extra = if which == 2 { zone.DaylightBias } else { zone.StandardBias };
    -i64::from(zone.Bias + extra) * 60
}

#[cfg(all(test, unix))]
mod installed_tests {
    #[test]
    fn a_program_on_the_path_is_found_and_another_is_not() {
        assert!(super::installed("sh"));
        assert!(!super::installed("no-such-agent-anywhere"));
    }
}
