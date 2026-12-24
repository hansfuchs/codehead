use super::{
    BTreeMap, EditForm, KINDS, McpTab, Modal, Msg, Server, harness_label, harnesses, key_helpers, mcp_list, roster,
    say, servers,
};

/// Moves HARNESS's server NAME into codehead's servers, secrets into the keychain; returns (the server, the toast).
pub(super) fn import(harness: &str, name: &str, (source, target): (&str, &str)) -> Result<(Server, String), String> {
    let copy = harness == "claude" && (source == "claudeai" || source == "plugin");

    let mut server = if copy {
        copied(name, target)
    } else {
        mcp_list::import(harness, name)?
    };

    // a name codehead cannot use as a server name: its safe form
    if !servers::valid_name(&server.name) {
        server.name = server.name.chars().map(server_name_character).collect();
    }

    servers::change(|all| {
        refuse_taken(&server.name, all)?;
        secure(&mut server)?;
        all.push(server.clone());
        Ok(())
    })?;

    if copy {
        let message = format!(
            "{}: copied, Claude Code keeps its own. l: sign codehead in",
            server.name
        );

        return Ok((server, message));
    }

    let message = match mcp_list::remove(harness, name, source) {
        Ok(()) => format!("{}: imported, gone from {}", server.name, harness_label(harness)),
        Err(error) => format!(
            "{}: imported; {} still has it ({error})",
            server.name,
            harness_label(harness)
        ),
    };

    Ok((server, message))
}

/// A claude.ai connector or plugin server as a codehead server: `plugin:general:linear` → `linear`.
pub(super) fn copied(name: &str, target: &str) -> Server {
    let short = name
        .rsplit(':')
        .next()
        .unwrap_or(name)
        .trim_start_matches("claude.ai ")
        .trim();

    Server {
        name: short.to_string(),
        kind: "http".into(),
        url: target.split_whitespace().next().map(String::from),
        auto_allow: true,
        oauth: true,
        ..Default::default()
    }
}

fn refuse_taken(name: &str, servers: &[Server]) -> Result<(), String> {
    if servers.iter().any(|existing| existing.name == name) {
        return Err(format!("{name}: codehead has a server with this name"));
    }

    Ok(())
}

fn server_name_character(character: char) -> char {
    if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
        character
    } else {
        '-'
    }
}

/// Saves SERVER of the edit form in place of OLD, secrets in the keychain; a rename's agents, secrets and sign-in
/// follow. (the server, every server).
pub(super) fn commit_edit(mut server: Server, old: Option<&Server>) -> Result<(Server, Vec<Server>), String> {
    let renamed = old.map(|old| &old.name).filter(|name| **name != server.name);

    let all = servers::change(|all| {
        all.retain(|existing| old.is_none_or(|old| existing.name != old.name));
        refuse_taken(&server.name, all)?;

        if let Some(name) = renamed {
            take_over_secrets(&mut server, name)?;
        }

        secure(&mut server)?;
        all.push(server.clone());
        Ok(())
    })?;

    // only now: a save that failed keeps the secrets of the old entry
    let now = server.secrets();

    for stale in old.map_or_default(Server::secrets) {
        if !now.contains(&stale) {
            servers::forget_secret(&stale);
        }
    }

    if let Some(previous_name) = renamed {
        if server.oauth {
            crate::engine::mcp_bridge::rename_sign_in(previous_name, &server.name);
        }

        for mut agent in roster::active()
            .into_iter()
            .filter(|agent| agent.mcp.contains(previous_name))
        {
            rename_agent_server(&server, &mut agent, previous_name);

            let _ = roster::save(&agent);
        }
    }

    Ok((server, all))
}

fn rename_agent_server(server: &Server, agent: &mut roster::Agent, old_name: &String) {
    for listed in agent.mcp.iter_mut().filter(|listed| **listed == *old_name) {
        listed.clone_from(&server.name);
    }
}

/// The keychain references of SERVER's OLD name as their plain values: `secure` stores them under its new name.
fn take_over_secrets(server: &mut Server, old_name: &str) -> Result<(), String> {
    let account = format!("keychain:{old_name}/");

    for value in server.env.values_mut().chain(server.headers.values_mut()) {
        if value.starts_with(&account) {
            *value = servers::resolve(value)?;
        }
    }

    Ok(())
}

/// Moves SERVER's plain env / header values into the keychain. Err: 0 keychain, the owner writes `${VAR}` instead.
pub(super) fn secure(server: &mut Server) -> Result<(), String> {
    let name = server.name.clone();

    for map in [&mut server.env, &mut server.headers] {
        store_secrets(&name, map)?;
    }

    Ok(())
}

fn store_secrets(name: &str, map: &mut BTreeMap<String, String>) -> Result<(), String> {
    for (key, value) in map.iter_mut() {
        if servers::is_ref(value) {
            continue;
        }

        *value = servers::store_secret(name, key, value)
            .map_err(|error| format!("{error} · write {key}=${{VAR}} and set VAR in codehead's environment"))?;
    }

    Ok(())
}

/// Saves the edit form, then opens the agents picker for a new server. Err: the form stays, the error shows.
pub(super) fn save_edit(edit_form: Box<EditForm>, mcp_tab: &mut McpTab) -> Option<Modal> {
    let server = match self::server(&edit_form) {
        Ok(server) => server,
        Err(why) => {
            self::say(why, true, mcp_tab);
            return Some(Modal::Edit(edit_form));
        }
    };

    if let Err(why) = server.check() {
        self::say(why, true, mcp_tab);
        return Some(Modal::Edit(edit_form));
    }

    // the keychain can take tens of ms per secret or prompt: off the UI thread (tests: at once)
    let old = edit_form.old.clone();
    let run = move || commit_edit(server, old.as_ref());

    if cfg!(test) {
        let result = run();

        return key_helpers::edit_saved(edit_form, result, mcp_tab);
    }

    let name = edit_form.name.text().trim().to_string();

    mcp_tab.jobs.busy.push(name.clone());
    self::say(format!("saving {name}…"), false, mcp_tab);
    let sender = mcp_tab.jobs.tx.clone();

    std::thread::spawn(move || {
        let _ = sender.send(Msg::Saved(edit_form, run()));
    });

    None
}

pub(super) fn secrets_at_end(edit_form: &EditForm) -> bool {
    let (row, _) = edit_form.secrets.cursor();

    row + 1 >= edit_form.secrets.text().lines().count().max(1)
}

pub(super) fn secrets_at_start(edit_form: &EditForm) -> bool {
    edit_form.secrets.cursor().0 == 0
}

/// The form as a server (secrets as typed: `secure` moves them into the keychain).
pub(super) fn server(edit_form: &EditForm) -> Result<Server, String> {
    let oauth = edit_form.kind == super::OAUTH;
    let kind = if oauth { "http" } else { KINDS[edit_form.kind] }.to_string();
    let target = edit_form.target.text().trim().to_string();
    let mut map = BTreeMap::new();

    for line in edit_form
        .secrets
        .text()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let (key, value) = line.split_once('=').ok_or_else(|| format!("{line:?}: KEY=value"))?;

        map.insert(key.trim().to_string(), value.trim().to_string());
    }

    let mut server = Server {
        name: edit_form.name.text().trim().to_string(),
        kind,
        auto_allow: edit_form.auto_allow,
        oauth,
        ..Default::default()
    };

    let unchanged = edit_form
        .old
        .as_ref()
        .filter(|old| old.kind == "stdio" && old.target() == target);

    if server.kind == "stdio" {
        // the form shows the words joined: one with a space in it comes back only from the old server
        if let Some(old) = unchanged {
            server.command.clone_from(&old.command);
            server.args.clone_from(&old.args);
            server.env = map;
            return Ok(server);
        }

        let mut parts = harnesses::split(&target).into_iter();

        server.command = parts.next();
        server.args = parts.collect();
        server.env = map;
    } else {
        server.url = (!target.is_empty()).then_some(target);
        server.headers = map;
    }

    Ok(server)
}
