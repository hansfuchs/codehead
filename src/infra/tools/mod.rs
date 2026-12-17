//! The tools codehead works with: the 1 list behind `codehead tools`, the setup wizard's tools
//! screen and the system notifications. codehead calls them, never bundles them.
//!
//! An install never runs unasked, and never as root: a recipe is a user-level install (npm -g,
//! brew, go install, cargo) the owner picked; a system package (`sudo apt install …`) is only
//! printed. portless's local CA goes into the OS trust store only after its own yes.

mod install;
pub(crate) use install::run;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Need {
    /// codehead does not work without it.
    Required,
    /// codehead works, with less safety.
    Recommended,
    /// 1 feature is off without it.
    Optional,
}

/// A user-level install: 0 root.
pub(crate) struct Recipe {
    /// The program on PATH that makes this recipe usable.
    pub needs: &'static str,
    pub command: &'static [&'static str],
    /// The lowest Node major version the tool runs on (0: no Node).
    pub node: u32,
}

pub(crate) struct Tool {
    pub name: &'static str,
    /// Found: 1 of these on PATH.
    pub bins: &'static [&'static str],
    pub need: Need,
    pub linux_only: bool,
    /// What codehead does without it.
    pub without: &'static str,
    pub recipes: &'static [Recipe],
    /// Its system package (apt, dnf, pacman, …): needs root, so codehead only prints the line.
    pub package: &'static str,
    pub docs: &'static str,
}

const fn brew(command: &'static [&'static str]) -> Recipe {
    Recipe {
        needs: "brew",
        command,
        node: 0,
    }
}

const fn go(command: &'static [&'static str]) -> Recipe {
    Recipe {
        needs: "go",
        command,
        node: 0,
    }
}

pub(crate) const ALL: [Tool; 12] = [
    Tool {
        name: "git",
        bins: &["git"],
        need: Need::Required,
        linux_only: false,
        without: "0 branches, 0 worktrees, 0 changes view",
        recipes: &[],
        package: "git",
        docs: "https://git-scm.com/downloads",
    },
    Tool {
        name: "bwrap",
        bins: &["bwrap"],
        need: Need::Recommended,
        linux_only: true,
        without: "agents run unsandboxed",
        recipes: &[],
        package: "bubblewrap",
        docs: "https://codehead.sh/docs/requirements/#sandbox",
    },
    Tool {
        name: "socat",
        bins: &["socat"],
        need: Need::Optional,
        linux_only: true,
        without: "Claude Code's own sandbox stays off (codehead's still runs)",
        recipes: &[],
        package: "socat",
        docs: "https://codehead.sh/docs/requirements/#sandbox",
    },
    Tool {
        name: "clipboard",
        bins: &["wl-copy", "xclip", "xsel"],
        need: Need::Optional,
        linux_only: true,
        without: "0 copy, 0 image paste",
        recipes: &[],
        package: "wl-clipboard",
        docs: "https://codehead.sh/docs/requirements/#optional",
    },
    Tool {
        name: "gh",
        bins: &["gh"],
        need: Need::Optional,
        linux_only: false,
        without: "0 pull requests and CI in the changes view",
        recipes: &[brew(&["brew", "install", "gh"])],
        package: "gh",
        docs: "https://cli.github.com",
    },
    Tool {
        name: "portless",
        bins: &["portless"],
        need: Need::Optional,
        linux_only: false,
        without: "agents use $CODEHEAD_PORT, 0 https://*.localhost",
        recipes: &[Recipe {
            needs: "npm",
            command: &["npm", "install", "-g", "portless"],
            node: 24,
        }],
        package: "",
        docs: "https://github.com/vercel-labs/portless",
    },
    Tool {
        name: "helix",
        bins: &["hx", "helix"],
        need: Need::Optional,
        linux_only: false,
        without: "the code tab runs Neovim, else 0 editor",
        recipes: &[brew(&["brew", "install", "helix"])],
        package: "helix",
        docs: "https://docs.helix-editor.com/install.html",
    },
    Tool {
        name: "yazi",
        bins: &["yazi"],
        need: Need::Optional,
        linux_only: false,
        without: "0 file browser (menu: yazi)",
        recipes: &[
            brew(&["brew", "install", "yazi"]),
            Recipe {
                needs: "cargo-binstall",
                command: &["cargo", "binstall", "-y", "yazi-build"],
                node: 0,
            },
        ],
        package: "",
        docs: "https://yazi-rs.github.io/docs/installation",
    },
    Tool {
        name: "gitleaks",
        bins: &["gitleaks"],
        need: Need::Optional,
        linux_only: false,
        without: "the secrets check shows -",
        recipes: &[
            brew(&["brew", "install", "gitleaks"]),
            go(&["go", "install", "github.com/zricethezav/gitleaks/v8@latest"]),
        ],
        package: "",
        docs: "https://github.com/gitleaks/gitleaks#installing",
    },
    Tool {
        name: "osv-scanner",
        bins: &["osv-scanner"],
        need: Need::Optional,
        linux_only: false,
        without: "the deps check shows -",
        recipes: &[
            brew(&["brew", "install", "osv-scanner"]),
            go(&[
                "go",
                "install",
                "github.com/google/osv-scanner/v2/cmd/osv-scanner@latest",
            ]),
        ],
        package: "",
        docs: "https://google.github.io/osv-scanner/installation/",
    },
    Tool {
        name: "hyperfine",
        bins: &["hyperfine"],
        need: Need::Optional,
        linux_only: false,
        without: "the benches show -",
        recipes: &[
            brew(&["brew", "install", "hyperfine"]),
            Recipe {
                needs: "cargo-binstall",
                command: &["cargo", "binstall", "-y", "hyperfine"],
                node: 0,
            },
            Recipe {
                needs: "cargo",
                command: &["cargo", "install", "--locked", "hyperfine"],
                node: 0,
            },
        ],
        package: "",
        docs: "https://github.com/sharkdp/hyperfine#installation",
    },
    Tool {
        name: "rtk",
        bins: &["rtk"],
        need: Need::Optional,
        linux_only: false,
        without: "tool output reaches the agents unfiltered",
        recipes: &[],
        package: "",
        docs: "https://github.com/rtk-ai/rtk",
    },
];

/// The system package managers: (program, the install line's start).
const MANAGERS: [(&str, &str); 6] = [
    ("apt-get", "sudo apt-get install"),
    ("dnf", "sudo dnf install"),
    ("pacman", "sudo pacman -S"),
    ("zypper", "sudo zypper install"),
    ("apk", "sudo apk add"),
    ("brew", "brew install"),
];

/// What this machine has: the facts every install decision reads (tests: a fixed machine).
pub(crate) struct Machine {
    pub linux: bool,
    pub wayland: bool,
    /// Node's major version (0: no Node).
    pub node: u32,
    pub has: fn(&str) -> bool,
}

impl Machine {
    pub(crate) fn this() -> Machine {
        Machine {
            linux: cfg!(target_os = "linux"),
            wayland: std::env::var_os("WAYLAND_DISPLAY").is_some(),
            node: node_major(),
            has: crate::infra::paths::on_path,
        }
    }

    /// The tools of this OS.
    pub(crate) fn tools(&self) -> Vec<&'static Tool> {
        ALL.iter().filter(|tool| self.linux || !tool.linux_only).collect()
    }

    pub(crate) fn found(&self, tool: &Tool) -> bool {
        tool.bins.iter().any(|bin| (self.has)(bin))
    }

    pub(crate) fn missing(&self) -> Vec<&'static Tool> {
        self.tools().into_iter().filter(|tool| !self.found(tool)).collect()
    }

    /// The 1st recipe of TOOL this machine can run.
    pub(crate) fn recipe(&self, tool: &Tool) -> Option<&'static Recipe> {
        tool.recipes
            .iter()
            .find(|recipe| (self.has)(recipe.needs) && self.node >= recipe.node)
    }

    /// 1 line that installs TOOL: its recipe, else its system package, else its docs.
    pub(crate) fn line(&self, tool: &Tool) -> String {
        if let Some(recipe) = self.recipe(tool) {
            return recipe.command.join(" ");
        }

        let manager = MANAGERS.iter().find(|(program, _)| (self.has)(program));

        match manager {
            Some((program, start)) if !tool.package.is_empty() => {
                format!("{start} {}", self.package(tool, program))
            }
            _ => tool.docs.to_string(),
        }
    }

    /// TOOL's package name for package manager PROGRAM.
    fn package(&self, tool: &Tool, program: &str) -> &'static str {
        match (tool.name, program) {
            ("gh", "pacman") => "github-cli",
            ("clipboard", _) if !self.wayland => "xclip",
            _ => tool.package,
        }
    }
}

pub(crate) fn get(name: &str) -> Option<&'static Tool> {
    ALL.iter().find(|tool| tool.name == name)
}

fn node_major() -> u32 {
    std::process::Command::new("node")
        .args(["-p", "process.versions.node.split('.')[0]"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .and_then(|out| String::from_utf8_lossy(&out.stdout).trim().parse().ok())
        .unwrap_or(0)
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
