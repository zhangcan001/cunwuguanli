use super::Result;
use serde::Serialize;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex, Weak,
};
use tauri::ipc::Channel;

#[derive(Default)]
pub(crate) struct SpreadsheetJobs {
    active: Mutex<Option<(String, Weak<AtomicBool>)>>,
}

#[derive(Clone, Serialize)]
pub(crate) struct Progress {
    stage: &'static str,
    complete: usize,
    total: usize,
}

#[derive(Default)]
pub(crate) struct Job {
    cancelled: Arc<AtomicBool>,
    progress: Option<Channel<Progress>>,
    #[cfg(test)]
    pause_during_write: Option<std::path::PathBuf>,
}

impl SpreadsheetJobs {
    pub(crate) fn start(&self, id: String, progress: Channel<Progress>) -> Result<Job> {
        if uuid::Uuid::parse_str(&id).is_err() {
            return Err("表格任务标识无效。".into());
        }
        let mut active = self.active.lock().map_err(|_| "无法访问表格任务。")?;
        if active
            .as_ref()
            .and_then(|(_, task)| task.upgrade())
            .is_some()
        {
            return Err("已有表格任务正在处理。".into());
        }
        let job = Job {
            progress: Some(progress),
            ..Job::default()
        };
        *active = Some((id, Arc::downgrade(&job.cancelled)));
        Ok(job)
    }

    pub(crate) fn cancel(&self, id: &str) -> Result<()> {
        let active = self.active.lock().map_err(|_| "无法访问表格任务。")?;
        if let Some(task) = active
            .as_ref()
            .filter(|(current, _)| current == id)
            .and_then(|(_, task)| task.upgrade())
        {
            task.store(true, Ordering::Release);
        }
        Ok(())
    }
}

impl Job {
    #[cfg(test)]
    pub(crate) fn cancel_fixture(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    #[cfg(test)]
    pub(crate) fn pause_during_write(mut self, marker: std::path::PathBuf) -> Self {
        self.pause_during_write = Some(marker);
        self
    }

    pub(crate) fn tick(&self, stage: &'static str, complete: usize, total: usize) -> Result<()> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err("表格任务已取消，档案保持原样。".into());
        }
        #[cfg(test)]
        if let Some(marker) = self
            .pause_during_write
            .as_ref()
            .filter(|_| stage == "write" && complete == 1)
        {
            std::fs::write(marker, b"in transaction").map_err(|_| "could not write test marker")?;
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        }
        if let Some(channel) = &self.progress {
            if complete == 0 || complete == total || complete % 128 == 0 {
                let _ = channel.send(Progress {
                    stage,
                    complete,
                    total,
                });
            }
        }
        Ok(())
    }
}
