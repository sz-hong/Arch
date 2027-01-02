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
    pub department_has_lead: bool,
}
pub type Directory = Map<String, Member>;
#[derive(Clone, Serialize, Deserialize)]
pub struct Spending {
    pub profile_id: String,
    pub limit_usd_micro: i64,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Board {
    #[serde(default)]
    pub automatic: Set<String>,
    // Existing automatic tasks may collect results but have no spending authority.
    #[serde(default)]
    pub spending: Map<String, Spending>,
    #[serde(default)]
    pub messages: Vec<Message>,
    #[serde(default)]
    pub caps: Map<String, i64>,
    pub tasks: Map<String, Task>,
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
    Authorize {
        id: String,
        profile_id: String,
        limit_usd_micro: i64,
    },
    Launch {
        id: String,
        goal: String,
        session: String,
        template: Option<String>,
    },
    Automate {
        id: String,
        enabled: bool,
    },
    Message {
        id: String,
        recipient: String,
        action: Action,
        body: String,
        priority: u8,
    },
    Reply {
        revision: u64,
        body: String,
    },
    SetCap {
        scope: String,
        limit_usd_micro: i64,
    },
    Extend {
        id: String,
        reason: String,
    },
    Review {
        id: String,
        accept: bool,
        reason: String,
    },
    CompleteTask {
        id: String,
    },
    Resume {
        id: String,
    },
    Direct {
        id: String,
        priority: u8,
        instruction: String,
    },
    Cancel {
        id: String,
    },
    Assign {
        id: String,
        goal: String,
        parent: Option<String>,
        needs: Set<String>,
        template: String,
        session: String,
        priority: u8,
    },
    Replan {
        id: String,
        needs: Set<String>,
        session: String,
        priority: u8,
    },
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
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Assigned,
    Running,
    Waiting,
    Blocked,
    Reviewing,
    Ready,
    Completed,
    Cancelled,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Task {
    pub goal: String,
    pub parent: Option<String>,
    pub needs: Set<String>,
    pub session: String,
    pub template: String,
    pub version: u64,
    pub stage: usize,
    pub state: State,
    pub priority: u8,
    pub order: u64,
    pub progress: Progress,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    pub stage: usize,
    pub version: u64,
    pub run: String,
    pub session: String,
    pub revision: u64,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Progress {
    pub run: Option<String>,
    pub checkpoints: Vec<Checkpoint>,
    pub reason: Option<String>,
    pub attempts: u16,
    #[serde(default)]
    pub stalled: u16,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Message {
    pub task: String,
    pub recipient: String,
    pub kind: Action,
    pub body: String,
    pub priority: u8,
    pub revision: u64,
    pub reply: Option<String>,
}
impl Board {
    /// Tasks that must be completed first: explicit needs, then direct children.
    pub fn dependencies<'a>(
        &'a self,
        id: &'a str,
        t: &'a Task,
    ) -> impl Iterator<Item = &'a String> {
        t.needs.iter().chain(
            self.tasks
                .iter()
                .filter(move |(_, child)| child.parent.as_deref() == Some(id))
                .map(|(k, _)| k),
        )
    }
    pub fn next(&self, session: &str) -> Option<&str> {
        if self
            .tasks
            .values()
            .any(|t| t.session == session && t.state == State::Running)
        {
            return None;
        }
        self.tasks
            .iter()
            .filter(|(id, t)| {
                t.session == session
                    && t.state == State::Assigned
                    && self
                        .current(t)
                        .is_ok_and(|stage| t.progress.attempts < stage.steps)
                    && self
                        .dependencies(id, t)
                        .all(|d| self.tasks[d].state == State::Completed)
            })
            .min_by_key(|(_, t)| (t.priority, t.order))
            .map(|(k, _)| k.as_str())
    }
    pub fn task(&self, id: &str) -> Result<&Task> {
        self.tasks.get(id).ok_or("unknown_task")
    }
    pub fn begin(&mut self, id: &str, run: String) -> Result<()> {
        let t = self.task(id)?;
        require(self.next(&t.session) == Some(id) && t.progress.attempts < self.current(t)?.steps)?;
        let t = self.tasks.get_mut(id).unwrap();
        t.progress.run = Some(run);
        t.progress.attempts += 1;
        t.progress.reason = None;
        t.state = State::Running;
        self.revision += 1;
        Ok(())
    }
    // Only the adapter supplies outcomes read from the recorded Run.
    pub fn observe(&mut self, id: &str, run: &str, success: bool) -> Result<()> {
        let t = self.task(id)?;
        require(t.state == State::Running && t.progress.run.as_deref() == Some(run))?;
        let review = self.current(t)?.review;
        self.revision += 1;
        if !success {
            let t = self.tasks.get_mut(id).unwrap();
            t.state = State::Blocked;
            t.progress.reason = Some("run_failed".into());
        } else if review {
            self.tasks.get_mut(id).unwrap().state = State::Reviewing
        } else {
            self.checkpoint(id)?
        }
        Ok(())
    }
    fn checkpoint(&mut self, id: &str) -> Result<()> {
        let last = self.task(id)?.stage + 1 == self.pinned(self.task(id)?)?.stages.len();
        let t = self.tasks.get_mut(id).unwrap();
        t.progress.checkpoints.push(Checkpoint {
            stage: t.stage,
            version: t.version,
            run: t.progress.run.take().ok_or("missing_run")?,
            session: t.session.clone(),
            revision: self.revision,
        });
        t.progress.attempts = 0;
        t.progress.stalled = 0;
        t.order = self.revision;
        if last {
            t.state = State::Ready
        } else {
            t.stage += 1;
            t.state = State::Assigned
        }
        Ok(())
    }

    pub fn roster(&self, people: &Directory) -> Map<String, Vec<String>> {
        self.templates
            .iter()
            .filter_map(|(k, v)| v.last().map(|w| (k.clone(), self.candidates(w, people))))
            .collect()
    }
    pub fn candidates(&self, template: &Template, people: &Directory) -> Vec<String> {
        let mut eligible = people
            .iter()
            .filter(|(_, m)| m.department == template.department && m.title == template.title)
            .map(|(sid, _)| {
                (
                    self.tasks
                        .values()
                        .filter(|t| {
                            t.session == *sid
                                && !matches!(t.state, State::Cancelled | State::Completed)
                        })
                        .count(),
                    sid.clone(),
                )
            })
            .collect::<Vec<_>>();
        eligible.sort();
        eligible.into_iter().map(|(_, id)| id).collect()
    }
    pub fn pinned(&self, t: &Task) -> Result<&Template> {
        self.template(&t.template, t.version)
    }
    pub fn template(&self, name: &str, version: u64) -> Result<&Template> {
        self.templates
            .get(name)
            .and_then(|v| v.iter().find(|v| v.version == version))
            .ok_or("unknown_workflow")
    }
    pub fn current(&self, t: &Task) -> Result<&Stage> {
        self.pinned(t)?.stages.get(t.stage).ok_or("invalid_stage")
    }
    fn validate_graph(&self) -> Result<()> {
        let mut resolved = Set::<&String>::new();
        while resolved.len() < self.tasks.len() {
            let before = resolved.len();
            for (id, t) in &self.tasks {
                if self.dependencies(id, t).all(|d| resolved.contains(d)) {
                    resolved.insert(id);
                }
            }
            if resolved.len() == before {
                return Err("invalid_dependency");
            }
        }
        Ok(())
    }
    // Apply on a copy; a rejected transition must never advance revision.
    pub fn apply(&self, change: Change, people: &Directory) -> Result<Self> {
        require(self.revision == change.revision)?;
        let mut next = self.clone();
        next.revision += 1;
        match &change.command {
            Command::Direct { id, .. }
            | Command::Replan { id, .. }
            | Command::Extend { id, .. }
            | Command::Automate { id, enabled: false } => {
                next.spending.remove(id);
            }
            _ => {}
        }
        next.transition(change.command, people)?;
        next.automatic
            .retain(|id| !matches!(next.tasks[id].state, State::Completed | State::Cancelled));
        next.spending.retain(|id, _| next.automatic.contains(id));
        for t in next
            .tasks
            .values_mut()
            .filter(|t| t.state == State::Assigned)
        {
            let wf = next.templates[&t.template]
                .iter()
                .find(|w| w.version == t.version)
                .ok_or("unknown_workflow")?;
            if t.progress.attempts >= wf.stages[t.stage].steps {
                t.state = State::Blocked;
            }
        }
        Ok(next)
    }
    fn transition(&mut self, command: Command, people: &Directory) -> Result<()> {
        match command {
            Command::Authorize {
                id,
                profile_id,
                limit_usd_micro,
            } => {
                let task = self.task(&id)?;
                require(
                    task.state == State::Assigned
                        && people.contains_key(&task.session)
                        && (1..=crate::MAX_MONEY).contains(&limit_usd_micro),
                )?;
                self.spending.insert(
                    id.clone(),
                    Spending {
                        profile_id,
                        limit_usd_micro,
                    },
                );
                self.automatic.insert(id);
            }
            Command::Launch {
                id,
                goal,
                session,
                template,
            } => {
                let m = people.get(&session).ok_or("assignment_expired")?;
                let template = if let Some(name) = template {
                    name
                } else {
                    let name = format!("studio-{}", self.revision);
                    let mut stages = Vec::new();
                    for (label, objective, acceptance, review) in [
                        ("分析", "整理需求與風險", "列出驗證條件", false),
                        (
                            "交付",
                            "提出具體方案與驗證步驟",
                            "由負責人審查交付內容",
                            true,
                        ),
                    ] {
                        let stage_name = format!("{label} · {}", self.revision);
                        require(!self.stages.contains_key(&stage_name))?;
                        self.transition(
                            Command::Stage {
                                department: m.department.clone(),
                                stage: Stage {
                                    name: stage_name.clone(),
                                    objective: objective.into(),
                                    acceptance: acceptance.into(),
                                    review,
                                    actions: Set::from([Action::SubmitStage, Action::CompleteTask]),
                                    steps: 4,
                                },
                            },
                            people,
                        )?;
                        stages.push(stage_name);
                    }
                    require(!self.templates.contains_key(&name))?;
                    self.transition(
                        Command::Publish {
                            department: m.department.clone(),
                            name: name.clone(),
                            title: m.title.clone(),
                            stages,
                        },
                        people,
                    )?;
                    name
                };
                self.transition(
                    Command::Assign {
                        id: id.clone(),
                        session,
                        template,
                        goal,
                        parent: None,
                        needs: Set::new(),
                        priority: 2,
                    },
                    people,
                )?;
                self.automatic.insert(id);
            }
            Command::Automate { id, enabled } => {
                let t = self.task(&id)?;
                if enabled {
                    require(
                        people.contains_key(&t.session)
                            && !matches!(t.state, State::Completed | State::Cancelled),
                    )?;
                    self.automatic.insert(id);
                } else {
                    self.automatic.remove(&id);
                }
            }
            Command::Message {
                id,
                recipient,
                action,
                body,
                priority,
            } => {
                let t = self.task(&id)?;
                require(
                    people.contains_key(&t.session)
                        && valid_label(&body)
                        && priority <= 4
                        && t.state == State::Assigned
                        && self.current(t)?.actions.contains(&action),
                )?;
                let wait = matches!(action, Action::RequestApproval | Action::RequestInformation);
                require(
                    matches!(
                        action,
                        Action::Communicate | Action::UpdateProgress | Action::ReportBlocked
                    ) || wait,
                )?;
                require(
                    recipient != t.session
                        && (recipient == "owner" || people.contains_key(&recipient)),
                )?;
                if action == Action::RequestApproval {
                    require(
                        recipient == "owner"
                            || people.get(&recipient).is_some_and(|m| {
                                m.lead && m.department == people[&t.session].department
                            }),
                    )?
                }
                let previous = self.messages.iter().filter(|msg| {
                    msg.task == id && msg.recipient == recipient && msg.kind == action
                });
                let repeat = previous.clone().any(|msg| msg.body == body);
                let count = previous.count();
                if wait {
                    let mut pending = vec![recipient.as_str()];
                    let mut visited = Set::new();
                    while let Some(sid) = pending.pop() {
                        if sid == t.session {
                            return Err("circular_wait");
                        }
                        if visited.insert(sid) {
                            for msg in &self.messages {
                                if msg.reply.is_none()
                                    && matches!(
                                        msg.kind,
                                        Action::RequestInformation | Action::RequestApproval
                                    )
                                    && self.tasks[&msg.task].state == State::Waiting
                                    && self.tasks[&msg.task].session == sid
                                {
                                    pending.push(&msg.recipient)
                                }
                            }
                        }
                    }
                }
                let t = self.tasks.get_mut(&id).unwrap();
                if count >= 6 || repeat && count >= 2 {
                    t.state = State::Blocked;
                    t.progress.reason = Some("escalate_to_lead".into());
                } else {
                    if wait {
                        t.state = State::Waiting
                    }
                    if action == Action::ReportBlocked {
                        t.state = State::Blocked;
                        t.progress.reason = Some(body.clone())
                    }
                    self.messages.push(Message {
                        task: id,
                        kind: action,
                        body,
                        priority,
                        recipient,
                        revision: self.revision,
                        reply: None,
                    });
                }
            }
            Command::Reply { revision, body } => {
                let msg = self
                    .messages
                    .iter_mut()
                    .find(|m| m.revision == revision)
                    .ok_or("unknown_message")?;
                let t = self.tasks.get_mut(&msg.task).ok_or("unknown_task")?;
                require(
                    t.state == State::Waiting
                        && valid_label(&body)
                        && people.contains_key(&t.session)
                        && msg.reply.is_none()
                        && matches!(
                            msg.kind,
                            Action::RequestInformation | Action::RequestApproval
                        )
                        && (msg.recipient == "owner" || people.contains_key(&msg.recipient)),
                )?;
                msg.reply = Some(body.clone());
                t.state = State::Assigned;
                t.order = self.revision;
                t.progress.reason = Some(body);
                t.priority = t.priority.min(msg.priority);
            }
            Command::SetCap {
                scope,
                limit_usd_micro,
            } => {
                require(
                    (0..=crate::MAX_MONEY).contains(&limit_usd_micro)
                        && (matches!(scope.as_str(), "project" | "run")
                            || people
                                .values()
                                .any(|m| scope == format!("department/{}", m.department))
                            || self.tasks.iter().any(|(id, t)| {
                                scope == format!("task/{id}")
                                    || scope == format!("stage/{id}/{}", t.stage)
                            })),
                )?;
                self.caps.insert(scope, limit_usd_micro);
            }
            Command::Extend { id, reason } => {
                let t = self.task(&id)?;
                require(
                    valid_label(&reason)
                        && t.state == State::Blocked
                        && (t.progress.attempts >= self.current(t)?.steps
                            || t.progress.stalled >= 3),
                )?;
                let t = self.tasks.get_mut(&id).unwrap();
                t.progress.attempts = 0;
                t.progress.stalled = 0;
                t.progress.reason = Some(reason);
            }
            Command::Review { id, accept, reason } => {
                let t = self.task(&id)?;
                require(
                    t.state == State::Reviewing
                        && valid_label(&reason)
                        && people.contains_key(&t.session),
                )?;
                if accept {
                    self.checkpoint(&id)?
                } else {
                    let t = self.tasks.get_mut(&id).unwrap();
                    t.progress.stalled += 1;
                    let directive = match t.progress.stalled {
                        1 => "correct",
                        2 => "replan",
                        _ => "escalate",
                    };
                    t.progress.reason = Some(format!("{directive}: {reason}"));
                    t.state = if t.progress.stalled >= 3 {
                        State::Blocked
                    } else {
                        State::Assigned
                    };
                }
            }
            Command::CompleteTask { id } => {
                let t = self.task(&id)?;
                require(
                    t.state == State::Ready
                        && people.contains_key(&t.session)
                        && self.current(t)?.actions.contains(&Action::CompleteTask),
                )?;
                self.tasks.get_mut(&id).unwrap().state = State::Completed;
            }
            Command::Resume { id } => {
                let t = self.task(&id)?;
                require(t.progress.stalled < 3 && t.progress.attempts < self.current(t)?.steps)?;
                let t = self.tasks.get_mut(&id).ok_or("unknown_task")?;
                require(t.state == State::Blocked && people.contains_key(&t.session))?;
                t.state = State::Assigned;
                t.order = self.revision;
            }
            Command::Direct {
                id,
                priority,
                instruction,
            } => {
                let t = self.tasks.get_mut(&id).ok_or("unknown_task")?;
                require(
                    priority <= 4
                        && valid_label(&instruction)
                        && !matches!(t.state, State::Completed | State::Cancelled),
                )?;
                t.priority = priority;
                t.progress.reason = Some(instruction);
                t.order = self.revision;
                // Existing work is preserved. An interrupted or unreviewed
                // result cannot advance after the Owner changes the brief.
                if matches!(
                    t.state,
                    State::Running | State::Ready | State::Reviewing | State::Waiting
                ) {
                    if t.state == State::Ready {
                        t.progress.checkpoints.pop();
                    }
                    t.state = State::Blocked;
                    for m in &mut self.messages {
                        if m.task == id
                            && m.reply.is_none()
                            && matches!(
                                m.kind,
                                Action::RequestApproval | Action::RequestInformation
                            )
                        {
                            m.reply = Some("superseded".into());
                        }
                    }
                }
            }
            Command::Cancel { id } => {
                let t = self.tasks.get_mut(&id).ok_or("unknown_task")?;
                require(!matches!(t.state, State::Completed | State::Cancelled))?;
                t.state = State::Cancelled;
            }
            Command::Assign {
                id,
                goal,
                parent,
                needs,
                template,
                session,
                priority,
            } => {
                let wf = self
                    .templates
                    .get(&template)
                    .and_then(|v| v.last())
                    .ok_or("unknown_workflow")?;
                require(
                    self.tasks.len() < 256
                        && parent.as_ref().is_none_or(|p| {
                            self.tasks
                                .get(p)
                                .is_some_and(|a| a.state == State::Assigned)
                        })
                        && valid_label(&id)
                        && valid_label(&goal)
                        && !self.tasks.contains_key(&id)
                        && priority <= 4
                        && self.candidates(wf, people).contains(&session),
                )?;
                self.tasks.insert(
                    id,
                    Task {
                        goal,
                        parent,
                        needs,
                        session,
                        template,
                        version: wf.version,
                        stage: 0,
                        state: State::Assigned,
                        priority,
                        order: self.revision,
                        progress: Progress::default(),
                    },
                );
                self.validate_graph()?;
            }
            Command::Replan {
                id,
                needs,
                session,
                priority,
            } => {
                let t = self.tasks.get(&id).ok_or("unknown_task")?;
                require(
                    priority <= 4
                        && matches!(t.state, State::Assigned | State::Blocked)
                        && self.candidates(self.pinned(t)?, people).contains(&session),
                )?;
                let t = self.tasks.get_mut(&id).unwrap();
                t.needs = needs;
                t.priority = priority;
                t.session = session;
                t.order = self.revision;
                self.validate_graph()?;
            }
            Command::Stage { department, stage } => {
                require(
                    people
                        .values()
                        .any(|m| m.department == department && m.department_has_lead)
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
                            .any(|m| m.department == department && m.department_has_lead)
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

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dispatch {
    pub project_id: String,
    pub revision: u64,
    pub task: String,
    pub max_output_tokens: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<crate::agent::Plan>,
    pub approval: Option<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submission {
    pub project_id: String,
    pub revision: u64,
    pub task: String,
    pub run_id: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn apply(b: &mut Board, command: Value) -> Result<()> {
        let mut people = Directory::new();
        for name in ["a", "b"] {
            people.insert(
                name.into(),
                Member {
                    agent: name.into(),
                    title: "Developer".into(),
                    department: "eng".into(),
                    lead: name == "a",
                    department_has_lead: true,
                },
            );
        }
        *b = b.apply(
            Change {
                project_id: "p".into(),
                revision: b.revision,
                command: serde_json::from_value(command).unwrap(),
            },
            &people,
        )?;
        Ok(())
    }
    fn setup() -> Board {
        let mut b = Board::default();
        apply(&mut b,json!({"kind":"stage","department":"eng","stage":{
        "name":"Review","objective":"Inspect","acceptance":"Records","actions":["submit_stage","complete_task","request_information"],"review":true,"steps":4}})).unwrap();
        apply(&mut b,json!({"kind":"publish","name":"dev","department":"eng","title":"Developer","stages":["Review"]})).unwrap();
        for session in ["a", "b"] {
            apply(&mut b,json!({"kind":"assign","id":session,"goal":"Inspect","session":session,"priority":2,"needs":[],"template":"dev"})).unwrap();
        }
        b
    }
    #[test]
    fn spending_requires_a_positive_explicit_grant_and_is_not_restored_by_resume() {
        let mut b = setup();
        let grant = |limit| json!({"kind":"authorize","id":"a","profile_id":"profile","limit_usd_micro":limit});
        assert!(apply(&mut b, grant(0)).is_err());
        apply(&mut b, grant(5000)).unwrap();
        assert_eq!(b.spending["a"].limit_usd_micro, 5000);
        assert!(!b.spending.contains_key("b"));
        for enabled in [false, true] {
            apply(
                &mut b,
                json!({"kind":"automate","id":"a","enabled":enabled}),
            )
            .unwrap();
            assert!(b.spending.is_empty());
        }
        apply(&mut b, grant(4000)).unwrap();
        apply(&mut b, json!({"kind":"cancel","id":"a"})).unwrap();
        assert!(b.spending.is_empty());
    }

    #[test]
    fn cycle_rejection_preserves_previous_wait() {
        let mut b = setup();
        let ask = |a: &str, b: &str| json!({"kind":"message","action":"request_information","id":a,"recipient":b,"body":"Which version?","priority":1});
        apply(&mut b, ask("a", "b")).unwrap();
        let rev = b.revision;
        assert_eq!(apply(&mut b, ask("b", "a")), Err("circular_wait"));
        assert_eq!(b.revision, rev);
        assert_eq!(b.next("a"), None);
        assert_eq!(b.next("b"), Some("b"));
    }
    #[test]
    fn no_checkpoint_until_accepted_and_no_silent_retry_after_escalation() {
        let mut b = setup();
        for i in 1..=3 {
            let run = i.to_string();
            b.begin("a", run.clone()).unwrap();
            assert!(b.observe("a", "unrelated", true).is_err());
            b.observe("a", &run, true).unwrap();
            apply(
                &mut b,
                json!({"kind":"review","id":"a","accept":false,"reason":"Missing report"}),
            )
            .unwrap();
            assert!(b.tasks["a"].progress.checkpoints.is_empty());
        }
        assert_eq!(b.tasks["a"].state, State::Blocked);
        let resume = json!({"kind":"resume","id":"a"});
        assert!(apply(&mut b, resume.clone()).is_err());
        apply(
            &mut b,
            json!({"kind":"extend","id":"a","reason":"New evidence"}),
        )
        .unwrap();
        apply(&mut b, resume).unwrap();
        assert_eq!(b.next("a"), Some("a"));
    }
    #[test]
    fn children_must_finish_first_and_mixed_cycles_fail() {
        let mut b = setup();
        apply(&mut b,json!({"kind":"assign","id":"child","parent":"a","needs":[],"goal":"Test","template":"dev","session":"a","priority":4})).unwrap();
        assert_eq!(b.next("a"), Some("child"));
        assert_eq!(
            apply(
                &mut b,
                json!({"kind":"replan","id":"child","session":"a","priority":1,"needs":["a"]})
            ),
            Err("invalid_dependency")
        );
    }
}
