//! Versioned employee workflows. Only Core supplies the directory and execution evidence.
use crate::organization::valid_label;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
type Result<T> = std::result::Result<T, &'static str>;
fn require(ok: bool) -> Result<()> {
    ok.then_some(()).ok_or("workflow_denied")
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    ToolCall,
    Communicate,
    Delegate,
    ExternalAgent,
    RequestApproval,
    RequestInformation,
    UpdateProgress,
    SubmitStage,
    ReportBlocked,
    CompleteTask,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    pub name: String,
    pub objective: String,
    pub acceptance: String,
    pub actions: Set<Action>,
    pub review: bool,
    pub steps: u16,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Template {
    pub department: String,
    pub title: String,
    pub stages: Vec<Stage>,
    pub version: u64,
}
#[derive(Clone, Deserialize)]
pub struct Member {
    pub department: String,
    pub title: String,
    pub agent: String,
    pub lead: bool,
}
pub type Directory = Map<String, Member>;
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Board {
    pub revision: u64,
    stages: Map<String, (String, Stage)>,
    templates: Map<String, Vec<Template>>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub project_id: String,
    pub revision: u64,
    pub command: Command,
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Stage {
        department: String,
        stage: Stage,
    },
    Publish {
        department: String,
        name: String,
        title: String,
        stages: Vec<String>,
    },
}
impl Board {
    // Apply on a copy; a rejected transition must never advance revision.
    pub fn apply(&self, change: Change, people: &Directory) -> Result<Self> {
        require(self.revision == change.revision)?;
        let mut next = self.clone();
        next.revision += 1;
        next.transition(change.command, people)?;
        Ok(next)
    }
    fn transition(&mut self, command: Command, people: &Directory) -> Result<()> {
        match command {
            Command::Stage { department, stage } => {
                require(
                    people
                        .values()
                        .any(|m| m.department == department && m.lead)
                        && valid_label(&stage.name)
                        && valid_label(&stage.objective)
                        && valid_label(&stage.acceptance)
                        && (1..=128).contains(&stage.steps)
                        && stage.actions.contains(&Action::SubmitStage)
                        && self
                            .stages
                            .get(&stage.name)
                            .is_none_or(|(d, _)| d == &department),
                )?;
                self.stages.insert(stage.name.clone(), (department, stage));
            }
            Command::Publish {
                department,
                name,
                title,
                stages,
            } => {
                require(
                    valid_label(&name)
                        && valid_label(&title)
                        && (1..=32).contains(&stages.len())
                        && people
                            .values()
                            .any(|m| m.department == department && m.lead)
                        && stages.iter().collect::<Set<_>>().len() == stages.len(),
                )?;
                let stages = stages
                    .iter()
                    .map(|k| {
                        self.stages
                            .get(k)
                            .filter(|(d, _)| d == &department)
                            .map(|(_, s)| s.clone())
                            .ok_or("unknown_stage")
                    })
                    .collect::<Result<Vec<_>>>()?;
                require(
                    stages
                        .last()
                        .is_some_and(|s| s.actions.contains(&Action::CompleteTask)),
                )?;
                let versions = self.templates.entry(name).or_default();
                require(versions.last().is_none_or(|v| v.department == department))?;
                versions.push(Template {
                    department,
                    title,
                    stages,
                    version: self.revision,
                });
            }
        }
        Ok(())
    }
}
