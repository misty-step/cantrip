use std::process::{Child, Command};

/// A helper and all its descendants, including inference workers.
#[derive(Clone)]
pub struct ProcessTree {
    #[cfg(unix)]
    group: libc::pid_t,
    #[cfg(windows)]
    job: std::sync::Arc<windows_job::Job>,
}

impl ProcessTree {
    /// Always create the group here. Adopting an arbitrary existing child's
    /// group could also signal the app or an unrelated service.
    pub(crate) fn spawn(command: &mut Command) -> std::io::Result<(Child, Self)> {
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(command, 0);
        let mut child = command.spawn()?;
        match Self::of(&child) {
            Ok(tree) => Ok((child, tree)),
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(err)
            }
        }
    }

    #[cfg(unix)]
    fn of(child: &Child) -> std::io::Result<Self> {
        Ok(Self {
            group: child.id() as libc::pid_t,
        })
    }

    #[cfg(windows)]
    fn of(child: &Child) -> std::io::Result<Self> {
        let job = windows_job::Job::new()?;
        job.assign(child)?;
        Ok(Self {
            job: std::sync::Arc::new(job),
        })
    }

    /// Asks the tree to stop: SIGTERM on Unix, as Node's `timeout` and
    /// `kill()` send. Windows has no gentler way than ending the job.
    pub fn terminate(&self) {
        #[cfg(unix)]
        self.signal(libc::SIGTERM);
        #[cfg(windows)]
        self.job.terminate();
    }

    /// Ends the tree at once.
    pub fn kill(&self) {
        #[cfg(unix)]
        self.signal(libc::SIGKILL);
        #[cfg(windows)]
        self.job.terminate();
    }

    #[cfg(unix)]
    fn signal(&self, signal: libc::c_int) {
        if self.group > 0 {
            // SAFETY: a negative pid signals the group this tree created.
            unsafe { libc::kill(-self.group, signal) };
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    #[test]
    fn private_group_stops_the_helper_and_its_worker() {
        let mut command = crate::desktop::background_process::command("/bin/sh");
        command
            .args(["-c", "sleep 10 & echo $!; wait"])
            .stdout(Stdio::piped());
        let (mut helper, group) = ProcessTree::spawn(&mut command).unwrap();
        let mut line = String::new();
        let mut reader = BufReader::new(helper.stdout.take().unwrap());
        reader.read_line(&mut line).unwrap();
        let worker = line.trim().parse::<libc::pid_t>().unwrap();
        // SAFETY: Both calls only inspect the process group of a live process.
        let own = unsafe { libc::getpgrp() };
        let worker_group = unsafe { libc::getpgid(worker) };
        assert_ne!(group.group, own);
        assert_eq!(group.group, worker_group);
        group.kill();
        helper.wait().unwrap();
        // The worker inherited the pipe. Killing just the shell leaves it open.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        assert_eq!(reader.read_line(&mut line).unwrap(), 0);
        assert!(std::time::Instant::now() < deadline);
    }
}

#[cfg(windows)]
mod windows_job {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };

    /// A job object that ends its processes when Cantrip closes it, or exits.
    pub struct Job(HANDLE);

    // SAFETY: a job handle may be used and closed from any thread.
    unsafe impl Send for Job {}
    // SAFETY: as above; the job functions used here are thread-safe.
    unsafe impl Sync for Job {}

    impl Job {
        pub fn new() -> std::io::Result<Self> {
            // SAFETY: null attributes and name create an anonymous job.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let job = Self(handle);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION =
                // SAFETY: the structure is plain data; zero is its empty value.
                unsafe { std::mem::zeroed() };
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: `limits` is the structure this information class reads.
            let set = unsafe {
                SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if set == 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(job)
        }

        pub fn assign(&self, child: &Child) -> std::io::Result<()> {
            // SAFETY: both handles are open for the duration of the call.
            if unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle() as HANDLE) } == 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        }

        pub fn terminate(&self) {
            // SAFETY: the handle is open until drop.
            unsafe { TerminateJobObject(self.0, 1) };
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle is open and closed only here.
            unsafe { CloseHandle(self.0) };
        }
    }
}
