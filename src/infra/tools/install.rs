//! `codehead tools`: what is found and what is missing; `codehead tools install`: the missing
//! ones, each command printed before it runs.

use std::process::Command;

use super::{Machine, Need, Tool};

const USAGE: &str =
    "usage: codehead tools                      found / missing, what codehead does without each, 1 install line
       codehead tools install [name…]     install the missing tools (0 names: all), each command printed first.
                                          0 root: a tool that needs a system package gets its line printed
       codehead tools trust               `portless trust`: portless's local CA into the OS trust store (may ask
                                          for your password). only this command and the setup's yes run it";

/// `codehead tools [install [name…] | trust]`.
pub(crate) fn run(args: &[String]) -> ! {
    let ok = match args.first().map(String::as_str) {
        None => report(&Machine::this()),
        Some("install") => {
            let names: Vec<&str> = args[1..].iter().map(String::as_str).collect();

            install(&Machine::this(), &names)
        }
        Some("trust") => trust_authority(),
        Some("-h" | "--help") => {
            println!("{USAGE}");
            true
        }
        Some(other) => crate::infra::terminal::fail(&format!("tools: unknown argument {other}\n{USAGE}"), 2),
    };

    std::process::exit(i32::from(!ok))
}

/// The table. false: codehead cannot work (a required tool or every harness is missing).
fn report(machine: &Machine) -> bool {
    let harnesses: Vec<&str> = crate::engine::harnesses::installed()
        .iter()
        .map(|harness| harness.name)
        .collect();

    println!("tools codehead works with (this command changes nothing):\n");

    if harnesses.is_empty() {
        println!("{}", row("harness", "MISSING", "agents cannot run"));
        println!("{}", row("", "", "https://codehead.sh/docs/requirements/"));
    } else {
        println!("{}", row("harness", "found", &harnesses.join(", ")));
    }

    for tool in machine.tools() {
        for line in tool_rows(machine, tool) {
            println!("{line}");
        }
    }

    if crate::infra::portless::ca_trusted() == Some(false) {
        println!(
            "{}",
            row("portless CA", "untrusted", "browsers warn on https://*.localhost")
        );
        println!("{}", row("", "", "portless trust (may ask for your password)"));
    }

    let missing = machine.missing();

    if missing.iter().any(|tool| machine.recipe(tool).is_some()) {
        println!("\ninstall the missing ones that need 0 root: codehead tools install");
    }

    !harnesses.is_empty() && !missing.iter().any(|tool| tool.need == Need::Required)
}

fn row(name: &str, state: &str, text: &str) -> String {
    format!("  {name:<12} {state:<10} {text}").trim_end().to_string()
}

/// The rows of TOOL: found, else what codehead does without it and its install line.
pub(super) fn tool_rows(machine: &Machine, tool: &Tool) -> Vec<String> {
    if machine.found(tool) {
        return vec![row(tool.name, "found", "")];
    }

    let state = match tool.need {
        Need::Required => "MISSING",
        Need::Recommended | Need::Optional => "missing",
    };

    vec![row(tool.name, state, tool.without), row("", "", &machine.line(tool))]
}

/// Install the tools NAMES (empty: every missing one). false: a step failed.
fn install(machine: &Machine, names: &[&str]) -> bool {
    let picked: Vec<&Tool> = if names.is_empty() {
        machine.missing()
    } else {
        names.iter().map(|name| named(name)).collect()
    };

    let mut ok = true;

    for tool in picked {
        ok &= install_tool(machine, tool);
    }

    if crate::infra::portless::ca_trusted() == Some(false) {
        println!("  portless: its local CA is not in the OS trust store (browsers warn on https://*.localhost).");
        println!("            codehead never adds it unasked: codehead tools trust");
    }

    ok
}

fn named(name: &str) -> &'static Tool {
    super::get(name).unwrap_or_else(|| {
        let known: Vec<&str> = super::ALL.iter().map(|tool| tool.name).collect();

        crate::infra::terminal::fail(&format!("tools: no tool {name} (known: {})", known.join(", ")), 2)
    })
}

fn install_tool(machine: &Machine, tool: &Tool) -> bool {
    if machine.found(tool) {
        println!("  [ok] {}: found", tool.name);
        return true;
    }

    let Some(recipe) = machine.recipe(tool) else {
        // 0 failure: codehead never runs a root install, the owner does
        println!(
            "  [!]  {}: 0 install without root here. run: {}",
            tool.name,
            machine.line(tool)
        );
        return true;
    };

    println!("  $ {}", recipe.command.join(" "));

    let done = Command::new(recipe.command[0])
        .args(&recipe.command[1..])
        .status()
        .is_ok_and(|status| status.success());

    if !done {
        println!("  [!]  {}: the install failed. {}", tool.name, tool.docs);
    } else if machine.found(tool) {
        println!("  [ok] {}: installed", tool.name);
    } else {
        println!(
            "  [!]  {}: installed, not on PATH yet (its bin dir on PATH?)",
            tool.name
        );
    }

    done
}

/// portless's local CA into the OS trust store: the owner ran this command, or said yes in the
/// setup. 0 other caller.
fn trust_authority() -> bool {
    match crate::infra::portless::ca_trusted() {
        None => {
            println!("  [!]  portless trust: 0 portless on PATH (codehead tools install portless)");
            return false;
        }
        Some(true) => {
            println!("  [ok] portless: local CA trusted");
            return true;
        }
        Some(false) => {}
    }

    println!("  $ portless trust");

    let done = Command::new("portless")
        .arg("trust")
        .status()
        .is_ok_and(|status| status.success());

    if done {
        println!("  [ok] portless: local CA trusted");
    } else {
        println!("  [!]  portless trust failed: run it later for https://*.localhost");
    }

    done
}
