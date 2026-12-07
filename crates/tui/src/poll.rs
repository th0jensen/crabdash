//! Collects the shown section from this computer on a worker thread, using the
//! same machine operations as the desktop app's local machine.
use crate::section::Section;
use machines::{
    machine::Machine,
    resources::{ResourceMonitor, ResourceUsage},
};
use services::{
    ServiceAction, Services,
    docker::{Docker, DockerAction, DockerNotInstalled},
};
use std::{
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread,
    time::Duration,
};
use utils::{
    container::{Container, details::ContainerDetails},
    disks::{Disk, Disks},
    services::ServiceItem,
};

const LOG_LINES: u32 = 200;

pub enum Request {
    Show(Section),
    Act(Action),
    /// A container's ID, for the details its expanded row shows.
    Inspect(String),
}

pub enum Action {
    Docker(String, DockerAction),
    Service(String, ServiceAction),
    /// A container's ID and name.
    DockerLogs(String, String),
    ServiceLogs(String),
}

pub enum Update {
    Usage(Result<ResourceUsage, String>),
    UsagePreview(ResourceUsage),
    Docker(Result<Vec<Container>, String>),
    Disks(Result<Vec<Disk>, String>),
    Services(Result<Vec<ServiceItem>, String>),
    Logs {
        title: String,
        text: Result<String, String>,
    },
    Done(Result<String, String>),
    Details(String, Result<ContainerDetails, String>),
}

pub fn spawn(section: Section) -> (Sender<Request>, Receiver<Update>) {
    let (requests, inbox) = channel();
    let (outbox, updates) = channel();
    thread::spawn(move || run(section, &inbox, &outbox));
    (requests, updates)
}

fn interval(section: Section) -> Duration {
    match section {
        Section::System => Duration::from_secs(2),
        Section::Docker => Duration::from_secs(3),
        Section::Disks | Section::Services => Duration::from_secs(10),
    }
}

fn run(mut section: Section, inbox: &Receiver<Request>, outbox: &Sender<Update>) {
    let mut machine = Machine::local_for_commands();
    let mut monitor = ResourceMonitor::default();
    loop {
        let update = smol::block_on(collect(&mut machine, &mut monitor, section, outbox));
        if outbox.send(update).is_err() {
            return;
        }
        match inbox.recv_timeout(interval(section)) {
            Ok(Request::Show(next)) => section = next,
            Ok(Request::Act(action)) => {
                // The refresh right after shows what the action changed.
                let update = smol::block_on(perform(&mut machine, action));
                if outbox.send(update).is_err() {
                    return;
                }
            }
            Ok(Request::Inspect(id)) => {
                let details = smol::block_on(machine.inspect_container(&id)).map_err(message);
                if outbox.send(Update::Details(id, details)).is_err() {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

pub fn message(error: anyhow::Error) -> String {
    if error.is::<DockerNotInstalled>() {
        return "Docker is not installed on this machine.".into();
    }
    format!("{error:#}")
}

async fn collect(
    machine: &mut Machine,
    monitor: &mut ResourceMonitor,
    section: Section,
    outbox: &Sender<Update>,
) -> Update {
    match section {
        Section::System => Update::Usage(
            machine
                .sample_resources_with_progress(|sample| {
                    // Core meters can appear before slower optional inventories.
                    if let Ok(usage) = monitor.preview(&sample) {
                        let _ = outbox.send(Update::UsagePreview(usage));
                    }
                })
                .await
                .and_then(|sample| monitor.update(sample))
                .map_err(message),
        ),
        Section::Docker => Update::Docker(machine.list_docker().await.map_err(message)),
        Section::Disks => Update::Disks(machine.list_disks().await.map_err(message)),
        Section::Services => Update::Services(machine.list_services().await.map_err(message)),
    }
}

pub async fn perform(machine: &mut Machine, action: Action) -> Update {
    match action {
        Action::Docker(id, action) => Update::Done(
            machine
                .container_action(&id, action)
                .await
                .map(|_| "Done".into())
                .map_err(message),
        ),
        Action::Service(name, action) => Update::Done(
            machine
                .service_action(&name, action)
                .await
                .map(|_| "Done".into())
                .map_err(message),
        ),
        Action::DockerLogs(id, name) => Update::Logs {
            title: format!("Logs: {name}"),
            text: machine
                .container_logs(&id, LOG_LINES)
                .await
                .map(String::from)
                .map_err(message),
        },
        Action::ServiceLogs(name) => Update::Logs {
            title: format!("Logs: {name}"),
            text: machine
                .service_logs(&name, LOG_LINES)
                .await
                .map(String::from)
                .map_err(message),
        },
    }
}

pub fn short_id(id: &str) -> &str {
    id.get(..12).unwrap_or(id)
}
