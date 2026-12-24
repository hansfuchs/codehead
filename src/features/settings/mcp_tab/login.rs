use super::{McpTab, Modal, harness_label, mcp_list, say, start_refresh};

/// A harness's CLI sign-in to its own server, run in the plain terminal: claude refuses one without a terminal.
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

    pub(super) fn login(&mut self, harness: &str, name: String) {
        let Some(argv) = mcp_list::login_command(harness, &name) else {
            self.modal = Some(Modal::Info {
                title: format!("{name} · sign in"),
                lines: vec![
                    format!("{} has 0 sign-in command codehead can run.", harness_label(harness)),
                    format!("Open {} and sign in to {name} there.", harness_label(harness)),
                ],
                login: None,
                edit: None,
            });
            return;
        };

        say(format!("signing in to {name} in the terminal"), false, self);
        self.login = Some(Login { name, argv });
    }

    /// The sign-in's CLI ended (false: it failed or did not start); the row shows "checking" until the refresh tells.
    pub(crate) fn login_ended(&mut self, login: &Login, result: Result<bool, String>) {
        let name = login.name.as_str();
        let refresh_running = self.jobs.refreshing;

        // codehead's own server: `enter` probes it, 0 harness lists it
        let own = login.argv.get(1).is_some_and(|word| word == "mcp-login");

        self.enter();

        match result {
            Ok(true) if own => say(format!("{name}: signed in"), false, self),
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

/// The signed-in server's state as the toast; a refresh older than the sign-in lists the old state: 1 more.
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
