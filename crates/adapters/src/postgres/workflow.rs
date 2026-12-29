//! Owner IPC only. Actor identities and assignment titles come from live_session.
use super::Failure::{self, Rejected};
use arch_runtime::workflow::{Board, Change, Directory, Member};
use serde_json::{Value, json};
use tokio_postgres::Transaction;

pub(super) async fn load(
    tx: &Transaction<'_>,
    project: &str,
) -> Result<(Board, Directory), Failure> {
    tx.query_opt(
        "SELECT id FROM project WHERE id=$1 AND archived_at IS NULL FOR UPDATE",
        &[&project],
    )
    .await?
    .ok_or(Rejected("not_found"))?;
    let mut people = Directory::new();
    for row in tx.query("SELECT s.id,s.department_id,s.title,s.agent_id,e.is_lead FROM live_session s JOIN employee e ON e.agent_id=s.agent_id WHERE s.project_id=$1 AND plan_hold(s.id) IS NULL",&[&project]).await?{
 people.insert(row.get(0),Member{department:row.get(1),title:row.get(2),agent:row.get(3),lead:row.get(4)});
 }
    let board=match tx.query_opt("SELECT state FROM employee_workflow WHERE project_id=$1 ORDER BY revision DESC LIMIT 1",&[&project]).await?{
 Some(row)=>serde_json::from_value(row.get(0)).map_err(|_|Rejected("integrity_error"))?,
 None=>Board::default()
 };
    Ok((board, people))
}
pub(super) async fn get(tx: &Transaction<'_>, project: &str) -> Result<Value, Failure> {
    let (board, people) = load(tx, project).await?;
    Ok(json!({"candidates":board.roster(&people),"board":board}))
}
pub(super) async fn save(
    tx: &Transaction<'_>,
    project: &str,
    board: &Board,
) -> Result<Value, Failure> {
    let state = json!(board);
    if state.to_string().len() > 131072 {
        return Err(Rejected("workflow_limit"));
    }
    tx.execute(
        "INSERT INTO employee_workflow(project_id,revision,state) VALUES($1,$2,$3)",
        &[&project, &(board.revision as i64), &state],
    )
    .await?;
    Ok(json!({"project_id":project,"revision":board.revision}))
}
pub(super) async fn change(tx: &Transaction<'_>, change: Change) -> Result<Value, Failure> {
    let project = change.project_id.clone();
    let (board, people) = load(tx, &project).await?;
    let next = board.apply(change, &people).map_err(Rejected)?;
    save(tx, &project, &next).await
}
