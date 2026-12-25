//! Ends a program that is still starting when CLI Workspaces is killed or
//! crashes. Only Windows needs it.
//!
//! When we're gone, so is the pseudo-terminal, and its console tells the
//! programs in it to end. They get about five seconds to tidy up. But a program
//! that hasn't come up by then misses that, and it and its console stay for
//! good, where nobody sees them. That takes a few milliseconds, on a busy
//! computer more than a second.
//!
//! So for its first [`STARTING`] a program is in a job, which Windows ends
//! together with us. Not longer: a job gives no time to tidy up, for example
//! when someone closes the terminal `cliws tui` runs in. What the program itself
//! starts is never in the job, so an editor opened from a shell stays open.

use std::time::Duration;

use portable_pty::Child;

/// Long enough for a program to come up on a very busy computer.
#[cfg_attr(not(windows), allow(dead_code))]
const STARTING: Duration = Duration::from_secs(30);

/// End `child` if this process goes away in the next [`STARTING`].
#[cfg(windows)]
pub fn guard(child: &dyn Child) {
    guard_for(child, STARTING);
}

#[cfg(not(windows))]
pub fn guard(_: &dyn Child) {}

#[cfg(windows)]
fn guard_for(child: &dyn Child, time: Duration) {
    let Some(process) = child.as_raw_handle() else {
        return;
    };
    let guarded = job::Job::around(process).and_then(|job| {
        std::thread::Builder::new()
            .name("pty-starting".into())
            .spawn(move || {
                std::thread::sleep(time);
                drop(job);
            })
    });
    if let Err(err) = guarded {
        // It has ended already, or it runs without this.
        tracing::debug!(%err, "couldn't guard a program while it starts");
    }
}

#[cfg(windows)]
mod job {
    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};

    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

    /// A job with one program in it. Windows closes it when this process ends,
    /// however that happens, and ends the program with it. Dropping it lets the
    /// program go on.
    pub struct Job(pub(super) Option<OwnedHandle>);

    impl Job {
        pub fn around(process: RawHandle) -> io::Result<Self> {
            // SAFETY: both arguments may be null: no name, and no program we
            // start inherits the handle, which would keep the job open.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the handle is new, and nothing else has it.
            let job = Self(Some(unsafe { OwnedHandle::from_raw_handle(handle) }));
            job.limit(JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK)?;
            // SAFETY: both handles are open.
            check(unsafe { AssignProcessToJobObject(handle, process) })?;
            Ok(job)
        }

        fn limit(&self, flags: JOB_OBJECT_LIMIT) -> io::Result<()> {
            let Some(handle) = &self.0 else {
                return Ok(());
            };
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = flags;
            // SAFETY: `limits` is what this class of information asks for, with its size.
            check(unsafe {
                SetInformationJobObject(
                    handle.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    std::ptr::from_ref(&limits).cast(),
                    size_of_val(&limits) as u32,
                )
            })
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            if let Err(err) = self.limit(JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK) {
                // Closed as it is, the job would end the program now.
                tracing::warn!(%err, "a program stays tied to this one");
                std::mem::forget(self.0.take());
            }
        }
    }

    fn check(ok: windows_sys::core::BOOL) -> io::Result<()> {
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};
    use std::time::Instant;

    #[test]
    fn a_program_that_has_come_up_goes_on_by_itself() {
        let mut program = Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        guard_for(&program, Duration::from_millis(100));
        std::thread::sleep(Duration::from_secs(1));
        let ended = program.try_wait().unwrap();
        program.kill().unwrap();
        assert_eq!(ended, None);
    }

    /// Such as an editor opened from a shell.
    #[test]
    fn what_a_program_started_does_not_end_with_it() {
        let mut shell = Command::new("cmd")
            .args(["/d", "/q", "/k", "prompt $H"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut job = job::Job::around(shell.as_raw_handle().unwrap()).unwrap();
        let mut input = shell.stdin.take().unwrap();
        input.write_all(b"ping -n 3 127.0.0.1\r\n").unwrap();
        let mut lines = BufReader::new(shell.stdout.take().unwrap())
            .lines()
            .map_while(Result::ok);
        let answer = |line: &String| line.contains("TTL=");
        assert!(lines.any(|line| answer(&line)), "ping runs");

        // What Windows does with the job when we're gone.
        drop(job.0.take());
        let deadline = Instant::now() + Duration::from_secs(5);
        while shell.try_wait().unwrap().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let ended = shell.try_wait().unwrap().is_some();
        drop(input); // until here, nothing told the shell to end
        assert_eq!(lines.filter(answer).count(), 2, "ping went on to its end");
        assert!(ended, "the shell ended with us");
    }
}
