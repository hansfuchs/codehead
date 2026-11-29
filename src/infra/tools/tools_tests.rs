use super::*;

fn machine(has: fn(&str) -> bool, node: u32) -> Machine {
    Machine {
        linux: true,
        wayland: true,
        node,
        has,
    }
}

fn tool(name: &str) -> &'static Tool {
    get(name).unwrap()
}

#[test]
fn a_recipe_needs_its_program_and_its_node_version() {
    let old_node = machine(|bin| bin == "npm", 22);
    let new_node = machine(|bin| bin == "npm", 24);

    assert!(old_node.recipe(tool("portless")).is_none(), "portless needs Node 24+");
    assert_eq!(new_node.line(tool("portless")), "npm install -g portless");
    assert_eq!(
        machine(|bin| bin == "cargo", 0).line(tool("hyperfine")),
        "cargo install --locked hyperfine",
        "0 brew, 0 cargo-binstall: the 3rd recipe"
    );
}

#[test]
fn a_system_package_is_a_printed_line_and_never_a_recipe() {
    let arch = machine(|bin| bin == "pacman", 0);

    assert!(arch.recipe(tool("bwrap")).is_none(), "root: codehead never runs it");
    assert_eq!(arch.line(tool("bwrap")), "sudo pacman -S bubblewrap");
    assert_eq!(arch.line(tool("gh")), "sudo pacman -S github-cli");
    assert_eq!(
        machine(|bin| bin == "apt-get", 0).line(tool("clipboard")),
        "sudo apt-get install wl-clipboard"
    );

    let on_x11 = Machine {
        wayland: false,
        ..machine(|bin| bin == "dnf", 0)
    };

    assert_eq!(on_x11.line(tool("clipboard")), "sudo dnf install xclip");
    assert_eq!(
        machine(|_| false, 0).line(tool("rtk")),
        "https://github.com/rtk-ai/rtk",
        "0 recipe, 0 package: its docs"
    );
}

#[test]
fn missing_lists_the_tools_of_this_os_without_a_binary() {
    let linux = machine(|bin| bin == "git" || bin == "xsel", 0);

    let names: Vec<&str> = linux.missing().iter().map(|missing| missing.name).collect();

    assert!(!names.contains(&"git") && !names.contains(&"clipboard"), "{names:?}");
    assert!(names.contains(&"bwrap") && names.contains(&"portless"), "{names:?}");

    let mac = Machine {
        linux: false,
        ..machine(|_| false, 0)
    };

    assert!(mac.missing().iter().all(|missing| !missing.linux_only));
}

#[test]
fn the_table_says_what_codehead_does_without_a_tool() {
    let arch = machine(|bin| bin == "pacman" || bin == "git", 0);

    let rows = install::tool_rows(&arch, tool("bwrap"));

    assert_eq!(rows[0], "  bwrap        missing    agents run unsandboxed");
    assert_eq!(rows[1].trim(), "sudo pacman -S bubblewrap");
    assert_eq!(install::tool_rows(&arch, tool("git")), ["  git          found"]);
}
