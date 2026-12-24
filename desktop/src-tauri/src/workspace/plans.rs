use super::Result;
use serde::{Deserialize, Serialize};
use std::{fs::File, io::Read, path::Path};

/// Product configuration, never an authentication mechanism.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Plan {
    #[default]
    Core,
    Plus,
    Pro,
    Enterprise,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Availability {
    Local,
    StandardContract,
    ExperimentalContract,
}

#[derive(Serialize)]
pub struct Capability {
    pub key: Feature,
    pub since: Plan,
    pub availability: Availability,
    pub included: bool,
    pub enabled: bool,
}

macro_rules! catalog {
    ($($name:ident => $since:ident, $state:ident;)*) => {
        #[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq, Hash)]
        #[serde(rename_all = "camelCase")]
        pub enum Feature { $($name,)* }

        impl Feature {
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];
            fn describe(self, plan: Plan) -> Capability {
                let (since, availability) = match self {
                    $(Self::$name => (Plan::$since, Availability::$state),)*
                };
                let included = plan >= since;
                Capability {
                    key: self, since, availability, included,
                    enabled: included && availability == Availability::Local,
                }
            }
        }
    };
}

catalog! {
    Editor => Core, Local;
    Byok => Core, Local;
    MultiCli => Core, Local;
    WorkspaceCommands => Core, Local;
    IsolatedTasks => Plus, Local;
    Inbox => Plus, Local;
    Handoff => Plus, Local;
    Graveyard => Plus, Local;
    BlastRadius => Pro, Local;
    Shadow => Pro, Local;
    Arena => Pro, Local;
    LineProvenance => Enterprise, ExperimentalContract;
    OrgLeases => Enterprise, ExperimentalContract;
    CausalGraph => Enterprise, ExperimentalContract;
    PolicyDryRun => Enterprise, ExperimentalContract;
    IdentityAudit => Enterprise, StandardContract;
    PrivateMarketplaceSync => Enterprise, StandardContract;
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    version: u8,
    plan: Plan,
}

#[derive(Serialize)]
pub struct Catalog {
    pub plan: Plan,
    pub features: Vec<Capability>,
}

impl Plan {
    /// The host passes app-local data for the current account. Never consult
    /// project files, IPC arguments, environment variables or network state.
    pub fn load(data: &Path) -> Self {
        let read = || -> Option<Self> {
            let file = File::open(data.join("workspace-plan.json")).ok()?;
            let mut bytes = Vec::new();
            file.take(1025).read_to_end(&mut bytes).ok()?;
            if bytes.len() > 1024 {
                return None;
            }
            let cfg: Config = serde_json::from_slice(&bytes).ok()?;
            (cfg.version == 1).then_some(cfg.plan)
        };
        read().unwrap_or_default()
    }

    pub fn catalog(self) -> Catalog {
        Catalog { plan: self, features: Feature::ALL.iter().map(|f| f.describe(self)).collect() }
    }

    pub fn enables(self, feature: Feature) -> bool {
        feature.describe(self).enabled
    }

    pub fn require(self, feature: Feature) -> Result<()> {
        self.enables(feature)
            .then_some(())
            .ok_or_else(|| "Esta operación no está habilitada en el perfil local.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashSet, fs};

    #[test]
    fn plans_are_additive_and_contracts_never_run() {
        let mut previous = HashSet::new();
        for (plan, count) in [(Plan::Core, 4), (Plan::Plus, 8), (Plan::Pro, 11), (Plan::Enterprise, 11)] {
            let features = plan.catalog().features;
            assert_eq!(features.len(), 17);
            let active: HashSet<_> = features.iter().filter(|f| f.enabled).map(|f| f.key).collect();
            assert!(previous.is_subset(&active));
            assert_eq!(active.len(), count);
            assert!(active.contains(&Feature::Editor) && active.contains(&Feature::Byok));
            assert!(plan.require(Feature::IdentityAudit).is_err());
            assert!(plan.require(Feature::LineProvenance).is_err());
            previous = active;
        }
        let all = Plan::Enterprise.catalog().features;
        assert!(all.iter().all(|f| f.included));
        assert_eq!(all.iter().filter(|f| f.availability == Availability::ExperimentalContract).count(), 4);
        assert_eq!(all.iter().filter(|f| f.availability == Availability::StandardContract).count(), 2);
    }

    #[test]
    fn local_config_fails_back_to_free_editor_even_when_corrupt() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("workspace-plan.json");
        assert_eq!(Plan::load(d.path()), Plan::Core);
        for bad in [
            "{",
            r#"{"version":2,"plan":"pro"}"#,
            r#"{"version":1,"plan":"admin"}"#,
            r#"{"version":1,"plan":"plus","enabled":true}"#,
            &" ".repeat(1025),
        ] {
            fs::write(&path, bad).unwrap();
            assert_eq!(Plan::load(d.path()), Plan::Core);
        }
        fs::write(path, r#"{"version":1,"plan":"plus"}"#).unwrap();
        assert_eq!(Plan::load(d.path()), Plan::Plus);
    }
}
