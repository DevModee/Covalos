//! A local wall clock, independent of provider billing. Expiry may cancel only the run that armed it.
use super::{App, Arc, AtomicBool, Ordering, PoisonError, kill_tree, thread};
use std::{sync::mpsc, time::Duration};
pub(super) const EXPIRED: &str = "El agente llegó al límite de tiempo de este turno. Se conserva lo que hizo. Podés continuar o cambiar el límite en Modelos y permisos.";
pub(super) struct Timer(mpsc::Sender<()>, thread::JoinHandle<bool>);

pub(super) fn start(app: &App, id: &str, stopped: &Arc<AtomicBool>, minutes: u32) -> Option<Timer> {
    if minutes == 0 {
        return None;
    }
    let (app, id, stopped) = (app.clone(), id.to_owned(), stopped.clone());
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        if !matches!(
            rx.recv_timeout(Duration::from_secs(u64::from(minutes) * 60)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            return false;
        }
        expire(&app, &id, &stopped)
    });
    Some(Timer(tx, worker))
}

fn expire(app: &App, id: &str, stopped: &Arc<AtomicBool>) -> bool {
    let child = {
        let mut runs = app.runs.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(run) = runs.get_mut(id).filter(|r| Arc::ptr_eq(&r.stopped, stopped)) else { return false };
        if stopped.swap(true, Ordering::AcqRel) {
            return false;
        }
        if let Some(gate) = run.permissions.as_mut() {
            gate.deny_all();
        }
        run.child.clone()
    };
    if let Some(c) = child.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        kill_tree(c);
    }
    true
}

pub(super) fn elapsed(timer: Option<Timer>) -> bool {
    let Some(Timer(cancel, worker)) = timer else {
        return false;
    };
    drop(cancel);
    worker.join().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::Run;
    #[test]
    fn expiry_cannot_cancel_a_later_turn_or_override_manual_stop() {
        let root = tempfile::tempdir().unwrap();
        let app = App::for_test(root.path());
        let current = Arc::new(AtomicBool::new(false));
        app.runs.lock().unwrap().insert(
            "same".into(),
            Run {
                epoch: 1,
                permissions: None,
                workspace: "w".into(),
                edits: false,
                child: Arc::default(),
                stopped: current.clone(),
            },
        );
        assert!(start(&app, "same", &current, 0).is_none());
        assert!(!elapsed(start(&app, "same", &current, 1)));
        assert!(!expire(&app, "same", &Arc::default()));
        assert!(!current.load(Ordering::Acquire));
        assert!(expire(&app, "same", &current));
        assert!(current.load(Ordering::Acquire));
        assert!(!expire(&app, "same", &current));
    }
}
