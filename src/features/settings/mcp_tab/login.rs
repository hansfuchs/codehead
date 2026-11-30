use super::{McpTab, Modal, harness_label, mcp_list, say, start_refresh};

/// A sign-in to a harness's own server: its CLI call. The screen runs it in the plain terminal
/// (codehead's view suspended): claude refuses a sign-in without a terminal.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Login {
    pub name: String,
    pub argv: Vec<String>,
}

impl McpTab {
    /// The sign-in the owner asked for, once: the screen runs it.
    pub(crate) fn take_login(&mut self) -> Option<Login> {
        self.login.take()
    }

    /// The sign-in's CLI ended (false: it failed or did not start): the toast, a refresh. Signed
    /// in: the row leaves "needs action" as "checking" until the refresh tells (up to 1 min.).
    pub(crate) fn login_ended(&mut self, name: &str, result: Result<bool, String>) {
        let refresh_running = self.jobs.refreshing;

        self.enter();

        match result {
            Ok(true) => {
                mark_checking(self, name);
                self.checking = Some((name.to_string(), refresh_running));
                say(format!("{name}: signed in · checking the connection"), false, self);
            }
            Ok(false) => say(
                format!("{name}: sign-in failed (its output is in the scrollback)"),
                true,
                self,
            ),
            Err(error) => say(format!("{name}: {error}"), true, self),
        }
    }
}

pub(super) fn login_mcp_tab(mcp_tab: &mut McpTab, harness: &str, name: String) {
    let Some(argv) = mcp_list::login_command(harness, &name) else {
        mcp_tab.modal = Some(Modal::Info {
            title: format!("{name} · sign in"),
            lines: vec![
                format!("{} has 0 sign-in command codehead can run.", harness_label(harness)),
                format!("Open {} and sign in to {name} there.", harness_label(harness)),
            ],
            login: None,
        });
        return;
    };

    say(format!("signing in to {name} in the terminal"), false, mcp_tab);
    mcp_tab.login = Some(Login { name, argv });
}

/// A refresh came after a sign-in: its server's state as the toast. A refresh that started
/// before the sign-in ended lists the old state: 1 more refresh.
pub(super) fn report_checked(mcp_tab: &mut McpTab) {
    let Some((name, before_sign_in)) = mcp_tab.checking.take() else {
        return;
    };

    if before_sign_in {
        mark_checking(mcp_tab, &name);
        mcp_tab.checking = Some((name, false));
        start_refresh(mcp_tab);
        return;
    }

    let state = mcp_tab
        .natives
        .iter()
        .find(|native| native.name == name)
        .map_or("gone", |native| native.status.state.as_str());

    match state {
        "connected" => say(format!("{name}: connected"), false, mcp_tab),
        "needs-auth" => say(format!("{name}: still needs sign-in"), true, mcp_tab),
        other => say(format!("{name}: {other} after the sign-in"), true, mcp_tab),
    }
}

/// Row NAME as "signed in · checking the connection": out of "needs action".
fn mark_checking(mcp_tab: &mut McpTab, name: &str) {
    if let Some(native) = mcp_tab.natives.iter_mut().find(|native| native.name == name) {
        native.status.state = "checking".into();
    }
}

#[cfg(test)]
impl McpTab {
    /// A harness's own server, as a refresh would list it.
    pub(crate) fn seed_native(&mut self, native: mcp_list::Native) {
        self.natives.push(native);
    }
}
