//! Coordinates a fixed number of isolated agent slots. The caller drives
//! agent execution and reports lifecycle events to the pool.

use crate::{
    Error, Result,
    worktree::{MergePreview, WorktreeHandle, WorktreeManager},
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LateralStatus {
    Idle,
    Running,
    WaitingApproval,
    ReadyForReview,
    Failed,
    Merged,
}

impl LateralStatus {
    fn is_terminal(self) -> bool {
        matches!(self, Self::Failed | Self::Merged)
    }
}

#[derive(Debug)]
pub struct LateralSlot {
    status: LateralStatus,
    worktree: Option<WorktreeHandle>,
    base_ref: String,
    started: Option<Instant>,
    heartbeat: Option<Instant>,
    finished: Option<Instant>,
    changed_files: usize,
}

impl LateralSlot {
    fn idle() -> Self {
        Self {
            status: LateralStatus::Idle,
            worktree: None,
            base_ref: String::new(),
            started: None,
            heartbeat: None,
            finished: None,
            changed_files: 0,
        }
    }

    pub fn status(&self) -> LateralStatus {
        self.status
    }

    pub fn worktree(&self) -> Option<&WorktreeHandle> {
        self.worktree.as_ref()
    }

    pub fn last_heartbeat(&self) -> Option<Instant> {
        self.heartbeat
    }

    /// Time since assignment, frozen once the slot is merged or failed.
    pub fn elapsed(&self) -> Duration {
        self.started
            .map_or(Duration::ZERO, |start| match self.finished {
                Some(end) => end.duration_since(start),
                None => start.elapsed(),
            })
    }

    /// The last changed-file count sampled by a heartbeat or transition.
    pub fn changed_files(&self) -> usize {
        self.changed_files
    }

    fn assigned_worktree(&self) -> Result<&WorktreeHandle> {
        self.worktree
            .as_ref()
            .ok_or_else(|| Error::Invalid("lateral slot is idle".into()))
    }
}

#[derive(Debug)]
pub struct LateralPool {
    manager: WorktreeManager,
    slots: Vec<LateralSlot>,
}

impl LateralPool {
    pub fn new(manager: WorktreeManager, capacity: usize) -> Self {
        Self {
            manager,
            slots: (0..capacity).map(|_| LateralSlot::idle()).collect(),
        }
    }

    /// Slot identifiers are indices in this slice.
    pub fn slots(&self) -> &[LateralSlot] {
        &self.slots
    }

    pub fn assign(&mut self, slug: &str, base_ref: &str) -> Result<usize> {
        let id = self
            .slots
            .iter()
            .position(|slot| slot.status == LateralStatus::Idle)
            .ok_or_else(|| Error::Invalid("no idle lateral slot".into()))?;
        let worktree = self.manager.create_worktree(slug, base_ref)?;
        let now = Instant::now();
        self.slots[id] = LateralSlot {
            status: LateralStatus::Running,
            worktree: Some(worktree),
            base_ref: base_ref.to_owned(),
            started: Some(now),
            heartbeat: Some(now),
            finished: None,
            changed_files: 0,
        };
        Ok(id)
    }

    /// Records liveness and refreshes the changed-file count.
    pub fn heartbeat(&mut self, id: usize) -> Result<()> {
        let slot = get_slot_mut(&mut self.slots, id)?;
        if !matches!(
            slot.status,
            LateralStatus::Running | LateralStatus::WaitingApproval
        ) {
            return Err(Error::Invalid(format!(
                "lateral slot {id} is {:?}",
                slot.status
            )));
        }
        slot.heartbeat = Some(Instant::now());
        slot.changed_files = self.manager.changed_files(slot.assigned_worktree()?)?;
        Ok(())
    }

    /// Updates the lifecycle after an agent or host event. The host must
    /// complete any approved merge before it reports `Merged`.
    pub fn transition(&mut self, id: usize, status: LateralStatus) -> Result<()> {
        use LateralStatus::*;

        let slot = get_slot_mut(&mut self.slots, id)?;
        let valid = matches!(
            (slot.status, status),
            (Running, WaitingApproval | ReadyForReview | Failed)
                | (WaitingApproval, Running | Failed)
                | (ReadyForReview, Running | Failed | Merged)
        );
        if !valid {
            return Err(Error::InvalidTransition {
                from: format!("{:?}", slot.status),
                to: format!("{status:?}"),
            });
        }
        // A missing or broken worktree must still be able to report failure.
        if status != Failed {
            slot.changed_files = self.manager.changed_files(slot.assigned_worktree()?)?;
        }
        let now = Instant::now();
        if status.is_terminal() {
            slot.finished = Some(now);
        }
        slot.heartbeat = Some(now);
        slot.status = status;
        Ok(())
    }

    pub fn merge_preview(&self, id: usize) -> Result<MergePreview> {
        let slot = self.slots.get(id).ok_or_else(|| missing_slot(id))?;
        if slot.status != LateralStatus::ReadyForReview {
            return Err(Error::Invalid(format!(
                "lateral slot {id} is {:?}",
                slot.status
            )));
        }
        self.manager
            .merge_preview(slot.assigned_worktree()?, &slot.base_ref)
    }

    /// Reclaims a terminal slot after Git removes its clean working tree.
    /// The slot stays assigned if removal fails, and the agent branch survives.
    pub fn release(&mut self, id: usize) -> Result<()> {
        let slot = get_slot_mut(&mut self.slots, id)?;
        if !slot.status.is_terminal() {
            return Err(Error::Invalid(format!(
                "lateral slot {id} is {:?}",
                slot.status
            )));
        }
        self.manager.remove_worktree(slot.assigned_worktree()?)?;
        *slot = LateralSlot::idle();
        Ok(())
    }
}

fn get_slot_mut(slots: &mut [LateralSlot], id: usize) -> Result<&mut LateralSlot> {
    slots.get_mut(id).ok_or_else(|| missing_slot(id))
}

fn missing_slot(id: usize) -> Error {
    Error::NotFound(format!("lateral slot {id}"))
}
