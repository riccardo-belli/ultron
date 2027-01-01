//! Claude Code together with the programs its tools start.
use std::ops::{Deref, DerefMut};
use tokio::process::Child;

/// On Windows the programs started by a process that ends go on by themselves. Here they all belong to one
/// job, and Windows ends them when this value goes away, also if Ultron crashes. On a Mac Claude ends its
/// own tools when it is asked to stop.
#[derive(Debug)]
pub(crate) struct Family {
    child: Child,
    #[cfg(windows)]
    _job: Option<job::Job>,
}

impl Family {
    pub(crate) fn of(child: Child) -> Self {
        Self {
            #[cfg(windows)]
            _job: job::Job::around(&child)
                .inspect_err(|error| tracing::warn!("What Claude starts may outlive it: {error:#}"))
                .ok(),
            child,
        }
    }
}

impl Deref for Family {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.child
    }
}

impl DerefMut for Family {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.child
    }
}

#[cfg(windows)]
mod job {
    use anyhow::{Context, Result};
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use tokio::process::Child;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows::core::PCWSTR;

    /// Closing the handle ends every process inside.
    #[derive(Debug)]
    pub(crate) struct Job(#[allow(dead_code)] OwnedHandle);

    impl Job {
        pub(crate) fn around(child: &Child) -> Result<Self> {
            let process = child.raw_handle().context("Claude has already ended")?;
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            unsafe {
                let job = OwnedHandle::from_raw_handle(CreateJobObjectW(None, PCWSTR::null())?.0);
                let handle = HANDLE(job.as_raw_handle());
                SetInformationJobObject(handle, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32)?;
                // It has just started and is still loading, so none of its own programs is left out.
                AssignProcessToJobObject(handle, HANDLE(process))?;
                Ok(Self(job))
            }
        }
    }
}
