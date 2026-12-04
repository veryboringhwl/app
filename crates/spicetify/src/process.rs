use std::ffi::OsStr;

use sysinfo::{ProcessesToUpdate, System};

pub(crate) fn process_running(name: &str) -> bool {
    let Ok(mut system) = System::new() else {
        tracing::warn!("failed to initialize process list");
        return false;
    };
    let refreshed = system.refresh_processes(ProcessesToUpdate::All, true);
    tracing::trace!(refreshed, "refreshed process list");
    system.processes().values().any(|process| process_name_matches(process.name(), name))
}

pub(crate) fn kill_image(name: &str) {
    let Ok(mut system) = System::new() else {
        tracing::warn!("failed to initialize process list");
        return;
    };
    let refreshed = system.refresh_processes(ProcessesToUpdate::All, true);
    tracing::trace!(refreshed, "refreshed process list");

    let mut found = false;
    for process in system.processes().values() {
        if !process_name_matches(process.name(), name) {
            continue;
        }
        found = true;
        if !process.kill() {
            tracing::warn!(%name, pid = process.pid().as_u32(), "failed to kill process");
        }
    }

    if !found {
        tracing::debug!(%name, "no matching process to kill");
    }
}

fn process_name_matches(actual: &OsStr, expected: &str) -> bool {
    let actual = actual.to_string_lossy();
    let actual = actual.strip_suffix(".exe").unwrap_or(&actual);
    let expected = expected.strip_suffix(".exe").unwrap_or(expected);
    actual.eq_ignore_ascii_case(expected)
}
