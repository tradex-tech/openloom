//! OS process-tree guard ensuring child inference engines cannot become orphans
//! even if the OpenLoom desktop process crashes or is forcefully terminated.

#[cfg(windows)]
pub struct ChildJobGuard {
    handle: isize,
}

#[cfg(windows)]
impl ChildJobGuard {
    /// Creates an anonymous Windows Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`
    /// and assigns `pid` to it. Dropping this guard closes the job handle and immediately
    /// terminates all processes in the job.
    pub fn attach(pid: u32) -> Option<Self> {
        use std::ffi::c_void;
        use std::mem::size_of;
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
        };

        unsafe {
            let job = CreateJobObjectW(None, None).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const c_void,
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok.is_err() {
                let _ = CloseHandle(job);
                return None;
            }

            let proc_handle = match OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid) {
                Ok(h) => h,
                Err(_) => {
                    let _ = CloseHandle(job);
                    return None;
                }
            };

            let assigned = AssignProcessToJobObject(job, proc_handle);
            let _ = CloseHandle(proc_handle);
            if assigned.is_err() {
                let _ = CloseHandle(job);
                return None;
            }

            Some(Self {
                handle: job.0 as isize,
            })
        }
    }
}

#[cfg(windows)]
impl Drop for ChildJobGuard {
    fn drop(&mut self) {
        use std::ffi::c_void;
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        if self.handle != 0 {
            unsafe {
                let _ = CloseHandle(HANDLE(self.handle as *mut c_void));
            }
            self.handle = 0;
        }
    }
}

#[cfg(not(windows))]
pub struct ChildJobGuard;

#[cfg(not(windows))]
impl ChildJobGuard {
    pub fn attach(_pid: u32) -> Option<Self> {
        None
    }
}
