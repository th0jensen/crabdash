//! One-shot commands behind the Rex plugin's palette actions: list containers
//! or services as `rex.ui.pick` rows, act on one, or page its logs. They read
//! and change this machine only, like the dashboard.
use crate::{
    pager,
    poll::{self, Action, Update},
};
use anyhow::{Context, Result, anyhow, bail};
use machines::machine::Machine;
use serde_json::{Value, json};
use services::{
    ServiceAction, Services,
    docker::{Docker, DockerAction},
};

/// `list docker|services`: one row per item, with the actions it offers now.
pub fn list(kind: &str) -> Result<()> {
    let mut machine = smol::block_on(Machine::local())?;
    let rows: Vec<Value> = match kind {
        "docker" => smol::block_on(machine.list_docker())
            .map_err(poll::message)
            .map_err(|e| anyhow!(e))?
            .iter()
            .map(|c| {
                let mut actions = vec![
                    if c.is_active_status() {
                        "stop"
                    } else {
                        "start"
                    },
                    "restart",
                ];
                if c.is_paused() {
                    actions.push("unpause");
                } else if c.is_running_status() {
                    actions.push("pause");
                }
                actions.push("logs");
                json!({
                    "id": c.id,
                    "title": c.name,
                    "subtitle": c.status,
                    "detail": poll::short_id(&c.id),
                    "icon": "package",
                    "actions": actions,
                })
            })
            .collect(),
        "services" => smol::block_on(machine.list_services())
            .map_err(poll::message)
            .map_err(|e| anyhow!(e))?
            .iter()
            .map(|s| {
                let actions = [
                    if s.is_running() { "stop" } else { "start" },
                    "restart",
                    "logs",
                ];
                json!({
                    "id": s.name,
                    "title": s.name,
                    "subtitle": s.description.clone().unwrap_or_default(),
                    "detail": s.status_label(),
                    "icon": "gear",
                    "actions": actions,
                })
            })
            .collect(),
        _ => bail!("Unknown list {kind:?}: use docker or services"),
    };
    println!("{}", Value::Array(rows));
    Ok(())
}

/// `act docker|services ID ACTION`: performs it and prints what happened.
pub fn act(kind: &str, id: &str, action: &str) -> Result<()> {
    let action = match (kind, action) {
        ("docker", "logs") | ("services", "logs") => return logs(kind, id),
        ("docker", action) => Action::Docker(id.into(), docker_action(action)?),
        ("services", action) => Action::Service(id.into(), service_action(action)?),
        _ => bail!("Unknown kind {kind:?}: use docker or services"),
    };
    let mut machine = smol::block_on(Machine::local())?;
    match smol::block_on(poll::perform(&mut machine, action)) {
        Update::Done(Ok(_)) => Ok(()),
        Update::Done(Err(error)) => bail!(error),
        _ => bail!("Unexpected result"),
    }
}

/// `logs docker|services ID`: the logs in Bless, or printed when there's none.
pub fn logs(kind: &str, id: &str) -> Result<()> {
    let action = match kind {
        "docker" => Action::DockerLogs(id.into(), id.into()),
        "services" => Action::ServiceLogs(id.into()),
        _ => bail!("Unknown kind {kind:?}: use docker or services"),
    };
    let mut machine = smol::block_on(Machine::local())?;
    let Update::Logs { text, .. } = smol::block_on(poll::perform(&mut machine, action)) else {
        bail!("Unexpected result");
    };
    let text = text.map_err(|e| anyhow!(e))?;
    match pager::find() {
        Some(bless) => pager::page(&bless, &text).context("Couldn't open Bless"),
        None => {
            print!("{text}");
            Ok(())
        }
    }
}

fn docker_action(name: &str) -> Result<DockerAction> {
    Ok(match name {
        "start" => DockerAction::Start,
        "stop" => DockerAction::Stop,
        "restart" => DockerAction::Restart,
        "pause" => DockerAction::Pause,
        "unpause" => DockerAction::Unpause,
        _ => bail!("Unknown container action {name:?}"),
    })
}

fn service_action(name: &str) -> Result<ServiceAction> {
    Ok(match name {
        "start" => ServiceAction::Start,
        "stop" => ServiceAction::Stop,
        "restart" => ServiceAction::Restart,
        _ => bail!("Unknown service action {name:?}"),
    })
}
