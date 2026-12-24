use super::{McpTab, Msg, servers};

impl McpTab {
    /// Background results in. true: something changed (redraw).
    pub(crate) fn poll(&mut self) -> bool {
        let mut any = false;

        poll_jobs(&mut any, self);

        if self.modal.is_none()
            && let Some(form) = self.failed.take()
        {
            self.modal = Some(super::Modal::Edit(form));
            any = true;
        }

        any
    }
}

fn finish_server_save(
    edit_form: Box<super::EditForm>,
    result: Result<(servers::Server, Vec<servers::Server>), String>,
    mcp_tab: &mut McpTab,
) {
    job_ended(edit_form.name.text().trim(), mcp_tab);

    let modal = super::key_helpers::edit_saved(edit_form, result, mcp_tab);

    // another modal opened meanwhile: it stays, a form with an error comes back after it
    match modal {
        Some(super::Modal::Edit(form)) if mcp_tab.modal.is_some() => mcp_tab.failed = Some(form),
        modal if mcp_tab.modal.is_none() => mcp_tab.modal = modal,
        _ => {}
    }
}

fn job_ended(name: &str, mcp_tab: &mut McpTab) {
    if let Some(at) = mcp_tab.jobs.busy.iter().position(|busy| busy == name) {
        mcp_tab.jobs.busy.remove(at);
    }
}

fn poll_jobs(any: &mut bool, mcp_tab: &mut McpTab) {
    while let Ok(message) = mcp_tab.jobs.rx.try_recv() {
        *any = true;

        match message {
            Msg::Refreshed(found) => {
                mcp_tab.jobs.refreshing = false;
                mcp_tab.natives = found.natives;
                mcp_tab.jobs.cli_errors = found.errors;
                super::report_checked(mcp_tab);
            }
            Msg::Probed => mcp_tab.jobs.probing = false,
            Msg::Saved(edit_form, result) => {
                finish_server_save(edit_form, result, mcp_tab);
            }
            Msg::Imported { harness, name, result } => {
                job_ended(&name, mcp_tab);
                super::imported(&harness, &name, result, mcp_tab);
            }
        }

        mcp_tab.statuses = servers::statuses();
    }
}
