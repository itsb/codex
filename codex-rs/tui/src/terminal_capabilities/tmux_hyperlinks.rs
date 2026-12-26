//! Best-effort tmux capability discovery for compact Markdown links.
//!
//! Hide destinations only when every attached client reports hyperlink support. An inconclusive
//! probe keeps the URL visible, so the label never hides the only usable destination.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

const PROBE_TIMEOUT: Duration = Duration::from_millis(100);
const MAX_OUTPUT: usize = 8192;

pub(super) async fn probe() -> bool {
    let Some(tmux) = std::env::var_os("TMUX") else {
        return false;
    };
    let Some(tmux) = tmux.to_str() else {
        return false;
    };
    // The socket path may contain commas. The final two fields are the server PID and session ID.
    let mut parts = tmux.rsplitn(3, ',');
    let _session = parts.next();
    let _pid = parts.next();
    let Some(socket) = parts
        .next()
        .filter(|socket| Path::new(socket).is_absolute())
    else {
        return false;
    };
    let Some(executable) = codex_utils_path::system_executable("tmux") else {
        return false;
    };

    let mut command = tokio::process::Command::new(executable);
    command
        .current_dir("/")
        .args([
            "-N",
            "-S",
            socket,
            "list-clients",
            "-F",
            "#{client_termname}\t#{client_termfeatures}",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);

    let Ok(Ok(output)) = tokio::time::timeout(PROBE_TIMEOUT, command.output()).await else {
        return false;
    };
    if !output.status.success() || output.stdout.len() > MAX_OUTPUT {
        return false;
    }
    let Ok(output) = std::str::from_utf8(&output.stdout) else {
        return false;
    };
    let mut clients = output.lines().peekable();
    if clients.peek().is_none() {
        return false;
    }
    clients.all(|client| {
        let Some((term, features)) = client.split_once('\t') else {
            return false;
        };
        !term.is_empty()
            && term != "dumb"
            && !term.starts_with("tmux")
            && !term.starts_with("screen")
            && features.split(',').any(|feature| feature == "hyperlinks")
    })
}
