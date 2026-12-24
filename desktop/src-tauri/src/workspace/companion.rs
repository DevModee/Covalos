//! In-memory protocol for a future, already authenticated companion transport.
//! No listener, automatic pairing, IPC export, project content or permanent grant.
use super::{Result, context, lease::Check, paths};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

const DENY: &str = "Solicitud de companion no autorizada o vencida.";
const MAX_TTL: Duration = Duration::from_secs(900);

/// Populated by Desktop, never deserialized from the companion request.
#[derive(Clone, PartialEq, Eq)]
pub struct Scope {
    pub device: String,
    pub account: String,
    pub workspace: String,
    pub epoch: u32,
    pub turn: String,
}

#[derive(Default)]
pub struct Rights {
    pub decide_once: bool,
    pub reply: bool,
}

/// Delivered once, in person, over the future pairing channel. Keep it outside
/// serialized messages, URLs, telemetry, front-end preferences and log output.
pub struct Secret(String);
impl Secret {
    pub fn into_token(self) -> String {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Running,
    Waiting,
    Done,
    Failed,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Question {
    Read { path: String },
    Edit { path: String },
    Verify { check: Check },
    Reply { question: String },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub turn: String,
    pub status: Status,
    pub pending: Option<Pending>,
}

#[derive(Serialize, Clone)]
pub struct Pending {
    pub ticket: String,
    pub question: Question,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    version: u8,
    turn: String,
    sequence: u64,
    action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum Action {
    Status {},
    Permission { ticket: String, allow: bool },
    Reply { ticket: String, text: String },
}

/// Returned only to Rust. The host rechecks its live run, epoch, request id
/// and lease under the same lock as local approval. Never grants a rule.
#[derive(Debug, Eq, PartialEq)]
pub enum Effect {
    DecideOnce { request: String, allow: bool },
    Answer { request: String, text: String },
}

pub struct Companion {
    scope: Scope,
    rights: Rights,
    digest: String,
    expires: Instant,
    sequence: u64,
    status: Status,
    pending: Option<(String, Pending)>,
}

impl Companion {
    /// Called only after an explicit local pairing gesture for this one turn.
    pub fn grant(scope: Scope, rights: Rights, duration: Duration) -> Result<(Self, Secret)> {
        if duration.is_zero()
            || duration > MAX_TTL
            || scope.epoch == 0
            || [&scope.device, &scope.account, &scope.workspace, &scope.turn]
                .iter()
                .any(|s| s.is_empty() || s.len() > 128 || s.chars().any(paths::invisible))
        {
            return Err(DENY.into());
        }
        let secret = Secret(format!("{}{}", paths::id()?, paths::id()?));
        Ok((
            Self {
                scope,
                rights,
                digest: paths::hash(secret.0.as_bytes()),
                expires: Instant::now() + duration,
                sequence: 0,
                status: Status::Running,
                pending: None,
            },
            secret,
        ))
    }

    pub fn revoke(&mut self) {
        self.digest.clear();
        self.pending = None;
    }

    fn live(&self, current: &Scope) -> Result<()> {
        if &self.scope != current || self.digest.is_empty() || Instant::now() >= self.expires {
            return Err(DENY.into());
        }
        Ok(())
    }

    /// Native updates invalidate the previous ticket, even for the same tool.
    pub fn publish(
        &mut self,
        current: &Scope,
        status: Status,
        pending: Option<(String, Question)>,
    ) -> Result<()> {
        self.live(current)?;
        self.pending = None;
        if matches!(self.status, Status::Done | Status::Failed | Status::Stopped)
            || (status == Status::Waiting) != pending.is_some()
        {
            return Err(DENY.into());
        }
        if let Some((request, question)) = pending {
            if request.is_empty() || request.len() > 128 {
                return Err(DENY.into());
            }
            match &question {
                Question::Read { path } | Question::Edit { path } => paths::check_source(path)?,
                Question::Reply { question } => context::check_text(question, 512)?,
                Question::Verify { .. } => {}
            }
            self.pending = Some((request, Pending { ticket: paths::id()?, question }));
        }
        self.status = status;
        Ok(())
    }

    /// Tokens belong to an authenticated transport, not the JSON envelope. The
    /// scope is supplied by the live host. Strict sequence and single-use tickets
    /// reject old packets even if a connection retries an approval.
    pub fn receive(
        &mut self,
        current: &Scope,
        bearer: &str,
        bytes: &[u8],
        deliver: impl FnOnce(Effect) -> Result<()>,
    ) -> Result<View> {
        self.live(current)?;
        if bearer.len() != 64 || paths::hash(bearer.as_bytes()) != self.digest || bytes.len() > 8192 {
            return Err(DENY.into());
        }
        let request: Request = serde_json::from_slice(bytes).map_err(|_| DENY)?;
        if request.version != 1
            || request.turn != self.scope.turn
            || self.sequence.checked_add(1) != Some(request.sequence)
        {
            return Err(DENY.into());
        }
        let effect = match request.action {
            Action::Status {} => None,
            Action::Permission { ticket, allow } => {
                let (request, pending) = self.pending.as_ref().ok_or(DENY)?;
                if !self.rights.decide_once
                    || ticket != pending.ticket
                    || matches!(pending.question, Question::Reply { .. })
                {
                    return Err(DENY.into());
                }
                Some(Effect::DecideOnce { request: request.clone(), allow })
            }
            Action::Reply { ticket, text } => {
                let (request, pending) = self.pending.as_ref().ok_or(DENY)?;
                if !self.rights.reply
                    || ticket != pending.ticket
                    || !matches!(pending.question, Question::Reply { .. })
                {
                    return Err(DENY.into());
                }
                context::check_text(&text, 4096)?;
                Some(Effect::Answer { request: request.clone(), text })
            }
        };
        self.sequence = request.sequence;
        if let Some(effect) = effect {
            // An ambiguous local delivery must never be retried as a new grant.
            self.pending = None;
            deliver(effect)?;
        }
        Ok(View {
            turn: self.scope.turn.clone(),
            status: self.status,
            pending: self.pending.as_ref().map(|p| p.1.clone()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    fn scope() -> Scope {
        Scope {
            device: "phone".into(),
            account: "local".into(),
            workspace: "project".into(),
            epoch: 8,
            turn: "T".into(),
        }
    }
    fn frame(sequence: u64, action: Value) -> Vec<u8> {
        serde_json::to_vec(&json!({"version":1,"sequence":sequence,"turn":"T","action":action})).unwrap()
    }

    #[test]
    fn narrow_one_shot_approval_is_bound_to_the_live_device_project_and_turn() {
        let rights = Rights { decide_once: true, reply: true };
        let (mut host, secret) = Companion::grant(scope(), rights, MAX_TTL).unwrap();
        let key = secret.into_token();
        host.publish(
            &scope(),
            Status::Waiting,
            Some(("local-id".into(), Question::Edit { path: "src/a.rs".into() })),
        )
        .unwrap();
        let status = frame(1, json!({"kind":"status"}));
        for other in [
            Scope { epoch: 9, ..scope() },
            Scope { device: "another".into(), ..scope() },
            Scope { account: "work".into(), ..scope() },
            Scope { workspace: "b".into(), ..scope() },
            Scope { turn: "other".into(), ..scope() },
        ] {
            assert!(host.receive(&other, &key, &status, |_| panic!()).is_err());
        }
        assert!(host.receive(&scope(), &"0".repeat(64), &status, |_| panic!()).is_err());
        assert!(host.receive(&scope(), &key, &frame(1, json!({"kind":"shell"})), |_| panic!()).is_err());
        let view = host.receive(&scope(), &key, &status, |_| panic!()).unwrap();
        let wire = serde_json::to_string(&view).unwrap();
        assert!(!wire.contains("local-id") && !wire.contains(&key));
        let ticket = view.pending.unwrap().ticket;
        let allow = json!({"kind":"permission","allow":true,"ticket":ticket});
        let mut changed = allow.clone();
        changed["tool"] = json!("shell");
        assert!(host.receive(&scope(), &key, &frame(2, changed), |_| panic!()).is_err());
        assert!(host.receive(&scope(), &key, &frame(3, allow.clone()), |_| panic!()).is_err());
        let reply = host
            .receive(&scope(), &key, &frame(2, allow.clone()), |effect| {
                assert_eq!(effect, Effect::DecideOnce { request: "local-id".into(), allow: true });
                Ok(())
            })
            .unwrap();
        assert!(reply.pending.is_none());
        for n in [2, 3] {
            assert!(host.receive(&scope(), &key, &frame(n, allow.clone()), |_| panic!()).is_err());
        }
        host.publish(
            &scope(),
            Status::Waiting,
            Some(("Q".into(), Question::Reply { question: "¿Qué archivo?".into() })),
        )
        .unwrap();
        let ticket = host
            .receive(&scope(), &key, &frame(3, json!({"kind":"status"})), |_| panic!())
            .unwrap()
            .pending
            .unwrap()
            .ticket;
        let packet = frame(4, json!({"kind":"reply","ticket":ticket,"text":"el primero"}));
        host.receive(&scope(), &key, &packet, |effect| {
            assert_eq!(effect, Effect::Answer { request: "Q".into(), text: "el primero".into() });
            Ok(())
        })
        .unwrap();
        host.revoke();
        assert!(host.receive(&scope(), &key, &frame(5, json!({"kind":"status"})), |_| panic!()).is_err());
    }

    #[test]
    fn read_only_by_default_drop_stale_requests_and_fail_closed_on_expiry() {
        let (mut host, secret) = Companion::grant(scope(), Rights::default(), MAX_TTL).unwrap();
        let key = secret.into_token();
        let question = Question::Verify { check: Check::Lint };
        host.publish(&scope(), Status::Waiting, Some(("R".into(), question.clone()))).unwrap();
        let ticket = host.pending.as_ref().unwrap().1.ticket.clone();
        let packet = frame(1, json!({"kind":"permission","allow":false,"ticket":ticket}));
        assert!(host.receive(&scope(), &key, &packet, |_| panic!()).is_err());
        host.rights.decide_once = true;
        host.publish(&scope(), Status::Waiting, Some(("S".into(), question))).unwrap();
        assert!(host.receive(&scope(), &key, &packet, |_| panic!()).is_err());
        host.publish(&scope(), Status::Done, None).unwrap();
        assert!(host.publish(&scope(), Status::Running, None).is_err());
        host.expires = Instant::now();
        assert!(host.receive(&scope(), &key, &frame(1, json!({"kind":"status"})), |_| panic!()).is_err());
    }
}
