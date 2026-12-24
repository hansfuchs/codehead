//! The text of `codehead help [command | all]`, and the subcommand a typo meant.

use crate::infra::terminal::fail;

/// `codehead help`.
const USAGE: &str = "codehead: write the task (+ notes, + Claude Code context), then work the thread with its agents.

usage: codehead                    the thread you opened last (esc esc: the start screen); 0 such thread: the
                                  code tab; 0 editor (setting code_editor) or 0 threads yet: the new-thread form
       codehead [-a agent[,agent…]] [-b branch] [-c] [-n] [title...]
       codehead --view <thread>   thread view of a thread (id or id prefix)
       codehead --cost <thread>   cost box of a thread, full screen
       codehead --tokens <thread> token report of a thread: where its input tokens go
       codehead --version         print the version
       codehead home [init]       what codehead keeps in the home repo; init: move agents, sequences, servers, settings there
       codehead setup [--dry]     the setup wizard; --dry: every screen, 0 writes, then the list of what a real run does
       codehead tools [install]   the tools codehead works with (gh, portless, yazi, …): found / missing, 1 install
                                  line each; install [name…]: the missing ones, 0 root; trust: portless trust (--help)
       codehead side-jobs [--check] who runs each side job (review, classify, commit, handoff, workers);
                                  --check: 1 small call per job in this dir, exit 1 on a fail
       codehead density [--check] [path…]
                                  blank lines between blocks in git's files below the paths: fixes them;
                                  --check: lists them, exit 1 on a find
       codehead comments [--strict] [--since <rev>] [path…]
                                  comments longer than 1 line, listed; --since: only lines added since that
                                  commit; --strict: exit 1 on a find
       codehead linear-key        a Linear API key from stdin into the keychain (issue trackers)
       codehead login-token <harness> [--remove]
                                  the login of a harness whose login the sandbox hides (macOS keychain):
                                  claude: claude setup-token, the token into the keychain; cursor: a
                                  sign-in into its file; piped stdin: the token from it. codehead's
                                  start does this on its own when due
       codehead account [list | add <claude|codex> <name> | remove <claude|codex> <name>]
                                  subscription accounts: an agent on `claude@work/opus` runs signed in to
                                  claude account work; add: a browser sign-in (the agent form runs it)
       codehead space [list | add <id> | folder <id> <path>]
                                  spaces (personal, work): a new thread takes the space of its repo's
                                  folder, else of its origin's GitHub owner, else your pick
       codehead --update          install the latest release (curl -fsSL https://codehead.sh/install | sh)
       codehead --checked <tree>  exit 0 + the source when the checks passed on that git tree (pre-push hook)
       codehead --kill-hosts      stop every thread host: its agents and their subagents end; the next
                                  message to a thread starts a new host (with the installed binary)
  -a  agents preselected for the new thread (default: 0: the form asks for 1)
  -b  branch for the new worktree (default: <prefix>/<title slug>, prefix \"task\")
  -c  copy the picked note paths to the clipboard, start nothing
  -n  dry run: print what would start, start nothing
  title text prefills the title input.

more: codehead help <command> · codehead help all (settings, keys, screens)";

/// `codehead help all`, below `USAGE`.
const MANUAL: &str = "config:  ~/.config/codehead.toml ($CODEHEAD_CONFIG overrides). keys, each overridden by its env var:
           notes  = \"~/notes\"   notes root ($CODEHEAD_NOTES; default: notes/ of the checkout it was
                                   built in, else of ~/.local/share/codehead)
           styles = \"~/styles\"  output styles ($CODEHEAD_STYLES; default: output-styles/ there)
           repo   = \"~/app\"     repo of the new tab's where rows ($CODEHEAD_REPO; default: the start dir's)
           prefix = \"task\"      branch prefix ($CODEHEAD_PREFIX)
           home   = \"~/home\"    home repo ($CODEHEAD_HOME_REPO). with home/codehead/ (codehead home init): settings
                                   there too, shared: codehead/settings.toml, this device: codehead/devices/<device>.toml
           device = \"mbp\"       this device's name (default: the host name)
           models = \"fable,opus,sonnet,haiku\"  Claude models ($CODEHEAD_MODELS; unset: Claude Code's own list)
           messages = \"bubbles\"  thread view messages: bubbles or lines ($CODEHEAD_MESSAGES)
           thoughts = \"hidden\"  thread view thoughts: hidden, folded or open ($CODEHEAD_THOUGHTS)
           [keys]   sidebar = \"alt+t\" ($CODEHEAD_SIDEBAR_KEY), quick = \"alt+m\" ($CODEHEAD_QUICK_KEY), command = \">\" ($CODEHEAD_COMMAND_KEY),
                    notifications = \"ctrl+n\"
           motion = \"on\"     animations: on or off ($CODEHEAD_MOTION)
           [colors] scheme = \"ember\" | \"lavender\" | \"coral\" | \"amber\" | \"paper\" ($CODEHEAD_SCHEME); accent, text, … = \"#RRGGBB\"
           [aliases]
           \"project:platform\" = \"~/projects/exampleorg/project/notes/platform/\"
           [prices.\"<model>\"] input = 1.25, cached = 0.125, output = 10.0   $ per 1M tokens, for
                                   harnesses that report 0 $ (codex, ACP); 0 entry: 0 $
settings: 4th tab (F4); its sub-tabs agents (the agent cards) and sequences too. enter edits a row, enter again saves it at once, esc: 0 change.
          space: the next option. ctrl+d: back to its default. ctrl+r: the file read again. ctrl+f: a search.
          path aliases (menu: add path alias): a adds one, enter edits it, d d removes it.
          path fields use the prompt's path suggestions: tab completes, esc closes suggestions.
          ↑↓: the rows, ←: the sections; tab: the sub-tabs, the tabs.
          environment variables override file values.
agents:  a new thread starts with 0 picked (-a picks some). a deleted agent leaves its threads;
         a thread left with 0 agents keeps its history until you add 1.
project: git repo of the current directory. the task's where rows: repo (enter: a 2-pane picker,
         left the parent's dirs, right the current dir's, ←→ out / in, type: filter, enter: pick;
         home repos without a clone: cloned first), then branch (enter: dropdown): the current
         branch (default, works there), main, the other branches (newest commit first), a new branch
         (main checkout, git switch -c, 0 worktrees), or a new branch + worktree (-b sets this).
         below it: checkout the picked branch (else the main checkout works as is), stash local
         changes that block the checkout (git stash). a start on main / master in an existing
         checkout: git pull --ff-only in the thread before the 1st turn (a failed pull: a note
         to the agents, the thread goes on). setting repo: the where rows start on that repo.
         0 git repos: the current directory itself (thread works in place)
prompt:  @: agent names. >: commands, in dropdowns above the prompt box (never over it; a submenu
         beside its parent, 0 room there: above them). max. 10 rows, ▲ ▼ on the right border: more rows.
         mention → files (of the repo / worktree), notes, threads, artifacts (urls in the Claude
           Code transcripts) → a list, oldest on top, the latest current; typed text: fuzzy filter.
           enter: the relative path / note path / thread name / url goes into the text.
         skills → the skills of the agents' harnesses (Claude Code, Codex: SKILL.md files of the
           user, the plugins, the project) with their description. enter: /name ($name: Codex).
         esc: 1 level back.
         a path (src/, ./a/b, ~/x/, /usr/lo): the entries of that directory in a dropdown, as the
         path is typed (dirs first; hidden ones after a `.`). relative: from the repo / worktree
         top, else the dir. tab inserts the row (a dir: its entries next); enter too, after ↑↓.
         aliases work as paths: project:platform/ lists the target directory. prompts retain
         short aliases; sent messages expand aliases to full paths.
         ctrl+v: clipboard image → [Image #n], a dropped image path too; text over
         1024 chars (code: never) → [Pasted text #n +L lines]. the files go into the message as a list.
drafts:  an unsent task goes to ~/.cache/codehead/drafts ($CODEHEAD_DRAFTS) after every key. the new tab
         shows \"view drafts (n)\" on top: enter lists them; enter loads 1, d d deletes it, esc: back.
         a started thread drops its draft. drafts older than 30 days go. \"save as draft\" (right of
         it) or ctrl+s: the task as a kept draft (★ saved, 0 cleanup by age), the form starts over.
         n in the menu: an empty form, the task on screen stays a draft. an agent's new thread (MCP
         thread_create): a kept draft \"from <agent>\", its thread as context; only you start it.
artifacts: codehead sets CLAUDE_CODE_ARTIFACT=1 for the sessions it starts: Claude Code agents can
         publish web artifacts (off by default in SDK sessions). a value set before codehead stays.
esc:     1 level back: never saves, never drops edits unasked (edited text: esc again within 2 s drops
         it; the agent form and reset ask).
keys:    1 key, 1 meaning: a letter key never acts with ctrl / alt / ⌘ held (alt+P never pushes).
         outward or destructive keys ask first: a 2nd press (d d, S S, ctrl+d ctrl+d, enter enter).
         the same keys on every screen: tab / shift+tab: the next / previous region (focus); arrows:
         inside it. ctrl+. (shift+F10 in any terminal): the context menu, the actions of the thing in
         focus, beside it. alt+t: opens, closes the threads. alt+m: quick. e: the IDE / editor at the thing. d d: delete. r: read again.
tabs:    start screen: F1-F4 (alt+1-4): code, new, merge, settings (word jumps: ctrl / alt+←→);
         alt+t: opens, closes the threads popup over them, as in a thread. the code tab: see
         \"editor\" below; alt+m c there: the new-thread form beside it. tab / shift+tab: the
         tabs row ↔ the tab's content (settings: its sub-tabs too). ←→ on a row of tabs: the next /
         previous tab; ↑↓: the fields.
quit:    ctrl+c 2× within 1 s (selected text: copied; the prompt keeps its text);
         menu → quit codehead. q never quits.
updates: 1 check per day (github.com releases, in the background). a newer release: 1 line after
         codehead quits. codehead --update installs it. $CODEHEAD_NO_UPDATE_CHECK=1: 0 checks.
tools:   a missing tool (codehead tools): a system notification (ctrl+n) with the command that fixes
         it. 0 installs unasked, 0 root, 0 change to the OS trust store. $CODEHEAD_NO_TOOL_NOTES=1: 0 notes.
layout:  $CODEHEAD_PROMPT_ROWS=2: the empty thread prompt has 2 text rows (default: 1/4 of the screen's rows over 16, max. 5).
debug:   $CODEHEAD_KEYLOG=1: every key event in ~/.cache/codehead/keys.log (a report on keys the
         terminal sends in a way codehead does not expect, e.g. the macOS double-space period).
inputs:  all text fields (title, prompt, agent form, filters, thread prompt): ctrl+z / ⌘z undo,
         ctrl+shift+z / ⌘⇧z redo (ctrl+y too). ⌘ keys need a terminal with the kitty keyboard protocol.
         Markdown lists (`- `, `* `, `1. `, 2 spaces per layer): enter starts the next item at the same
         layer; enter / backspace on an empty item: 1 layer out (1st layer: the marker goes), space: 1 layer in.
start:   the new tab: the prompt first (its 1st line: the thread title, unless the title field has one),
         then title, repo, space, branch, options, issue, access, devices, agents (ctrl+. on a card: its sequence), notes. type, ctrl+enter. notes: ↓ to the notes field, enter.
threads: worktrees, then recent Claude Code sessions. enter on a session:
         new thread in its dir, its last response as context.
thread view: the thread's agents on top (sprite, model, working / idle / waits on you; ★ the lead),
         the stream (every message, tool run and open question, from the thread's event log), the
         prompt below, the cost box beside it (screens ≥ 100 columns).
         tab / shift+tab: the next / previous region: the threads, the agents box (←→ an agent, its menu
         above it: sequence, remove: 2 enters, replace with: an agent off the thread takes over, sequence too),
         the view (changes: the source control panel, the repo tabs, the review; merge; files), an open
         question, the prompt.
         ctrl+.: the context menu of the region (shift+F10, the menu key: any terminal).
         below the prompt: who gets the message, where the thread works (repo ⎇ branch, (worktree);
         1 per checkout, read again every 3 s).
         a message without @name goes to the lead; @name: to that agent (an agent not on the thread
         joins it). agents message each other with the `send` tool of codehead's MCP server.
         wheel, pgup / pgdn, shift+↑↓: scroll · esc: back to live, else interrupt (after 0.5 s) · esc esc: back.
         send: ctrl+enter (⌘enter, alt+enter); ctrl+s never sends. a question: ↑↓ space enter 1-9,
         letters: Other, tab: the prompt (shift+tab: back to the question). a new question takes the keys only on an empty prompt
         after 1 s of 0 keys; else it waits for shift+tab (0 typed key answers it by surprise).
         click a link: open it; ctrl+click: any URL on screen. ctrl+c: copies the prompt's selection,
         else 2× within 1 s closes codehead.
         #: shortcuts (settings → shortcuts): #name stands for its text; tab / enter puts the text in,
         a #name left in the prompt: its text on send. ↑↓ in any dropdown: the row into the text at once.
         >: commands, as in the task prompt (files: of the thread's worktree), and
         branch: a copy of the thread (events, members, dir); each agent's next session forks its
         own (claude --fork-session, codex thread/fork, ACP session/fork, else the log on top). the old thread stays.
         @: agent names. ←→ on a name: + add, or ⇄ replace an agent of the thread: on send, the old
         agent leaves and the new one gets the message with the old one's last messages.
         menu → IDE on the worktree (every pane): the IDE on the repo root, several repos: a picker (setting editor: auto, code, cursor, zed, idea …).
         views (row 0): F1-F5 (alt+1-5): code, changes, chat, merge, files, the keys go with it. tab: the next region,
         esc: back to the view. yazi: files view ctrl+., menu. changes: 1 box per file in review
         order (schema, logic, config, UI, docs, tests, generated), j k hunk, ctrl+↑↓ file,
         v reviewed (a comment: resolved), enter fold (a comment: edit), e IDE at the line, ctrl+. → w side by
         side / unified, r read git again, ctrl+f filter, c comment (a finding: into the batch), d d
         delete a comment / dismiss a finding. ←: the panel.
         the panel's ctrl+. (right of the panel): its row's actions, then the ship steps under
         \"ship\": ship (agent: commit, push, PR, review, CI green), push, fetch + rebase, create PR /
         PR draft (agent, commits only), open the PR (gh), open PR on top: update its
         description (agent), merge it, CI log → agents (a stopped rebase: the agents resolve,
         continue, abort); outward steps: enter enter.
         ↑ on the 1st row of a PR's diff: its views row.
         sequence waits (gate, loop max, role with 0 agent): a question in the picker under the stream,
         after the agents' ones; shift+tab: pick, text in the prompt goes along as the note.
         ctrl+enter: a message to the waiting agent, the wait stays (the prompt's border says so).
         a gate's `changes` with an empty prompt: type what to change, ctrl+enter sends, esc cancels.
         > sequence: the sequence's steps.
         ctrl+f: the search bar below the chat (the chat's messages, notes, shell, tool calls);
         enter / ↑ the next older match, shift+enter the next newer one, esc closes.
         ↓: the agent row below it, ←→ picks 1: only its messages, the rest hides; ↑: back.
         tool runs (▸): click opens / closes the calls (input + output); ctrl+. → o: all.
         thoughts (setting thoughts = hidden | folded | open): ∴ rows, a click opens 1, ctrl+. → t: all.
         ctrl+v pastes a clipboard image as [Image #n], a dropped image path too. pasted text over
         1024 chars (code: never): [Pasted text #n +L lines]. both go in as attachments.
         a click on a marker or a 📎 row: the files view on the file (section attachments), ctrl+.: yazi.
         files view, web artifacts on top: ◈ pages an agent published (Claude artifacts), ↗ pages it only
         linked (claude.ai, chatgpt.site, grok.me, pages.grok.bot, devinapps.com). e: the browser.
         files view: images + pdf page 1 drawn in Ghostty, kitty, Rio, iTerm2, WezTerm, sixel
         terminals (setting previews = auto | kitty | iterm2 | sixel | off; 0 in tmux, zellij, screen).
         ⌘/ctrl+Enter (alt+Enter) sends, Enter: new line. ↑ on the 1st row of an empty
         prompt / ↓ on the last: the thread's sent messages.
         agent questions and permission requests: ↑↓ / 1-9 / space / enter on the empty prompt, or a
         click on a choice.
engine:  codehead runs the agents itself. 1 host process per thread (codehead host <id>, detached:
         agents keep working after codehead closes; it exits 15 min. after the last turn). it runs 1
         harness session per agent and resumes it on the agent's next message. harnesses: claude
         (claude -p, stream-json), codex, opencode, goose, cursor, pi, omp, devin, grok, kimi, amp,
         hermes, openclaw, gemini, copilot, kiro, droid, vibe, muse (Agent Client Protocol; $CODEHEAD_ACP_<NAME> or `command` in the agent
         file: another command). every harness runs in an OS sandbox (bwrap / Seatbelt; setting sandbox: os | container | ssh:<host> |
         provider:<name> | off; container: Docker / Podman, image from .devcontainer/; ssh / provider: the
         thread's host on that box, its socket forwarded, its code by git push, pushes back here):
         0 ~/.ssh, writes in its worktree; git push and gh pr run in the host. ACP autopilot: guarded commands
         (force push, sudo, …) still ask. records: ~/.local/share/codehead/threads/<id>/ (thread.json,
         events.jsonl; $CODEHEAD_HOME). agents: ~/.config/codehead/agents/<name>.toml.
         sockets: $XDG_RUNTIME_DIR/codehead. logs: ~/.local/share/codehead/logs.
         codehead ctl <thread> '<json>': 1 command to a thread's host (scripts).
editor:  alt+1 (F1) on every tab: the code tab, the keys in its editor. alt+m there: its menu:
         c the chat beside it (start screen: the new-thread form, with the file and the selected lines),
         t the terminals (below), alt+m again the whole menu. esc in the chat: the
         editor, the chat stays. esc esc in a thread: the start screen. the editor
         gets every key but alt+1-5, F1-F5, ctrl+t, alt+m and the sidebar's (alt+t, ctrl+p): esc and tab
         are the editor's. ctrl+p for the editor too: set keys.sidebar (\"alt+t\" will do).
         a terminal that keeps alt+digit for itself (its tabs): F1.
         an agent's edit locks that file here until the agent is done with it, 2 min at most;
         a command over 3 s or 30 s without an edit opens it. ctrl+enter: take it back, or save it
         when an agent asks. alt+w: watch the edits live (esc: stop the agents).
terminals: ctrl+t in the code tab (setting keys.terminal): from the editor to its terminal and back,
         the 1st press starts your $SHELL in the checkout. alt+m there lists them: 1-9 or enter go,
         + new, / a tile, x end, p at the right / at the bottom, 2 rows: its text as a draft in the
         chat, its output in the editor. the size: drag the edge. shift+pgup, shift+pgdn: scroll.
         every other key is the shell's. 9 per checkout; they end with codehead.
threads: alt+t on every screen (setting keys.sidebar; ctrl+p, the older key, too while it is not
         set): opens the threads popup over the view. esc, alt+t or a click beside it closes it.
         quick → b: the same key.
quick:   alt+m on every screen (setting keys.quick): new, home, settings, notifications + the
         commands of the screen + its keys. ↑↓ move, enter or a row's letter runs, esc / tab /
         alt+m closes. ctrl+i, the older key, still works outside the editor while the
         setting is not set. macOS without option as alt: set both keys, e.g. F7 and F8.";

/// The lines of `USAGE` on COMMAND; None: it has 0 lines there.
pub(crate) fn help_of(command: &str) -> Option<String> {
    let heads = |line: &str| line.trim_start_matches("usage:").trim_start().starts_with("codehead");

    let mut lines = USAGE
        .lines()
        .skip_while(|line| !heads(line) || line.split_whitespace().nth(1) != Some(command));
    let first = lines.next()?.trim();
    let rest: Vec<&str> = lines
        .take_while(|line| line.starts_with("          ") && !heads(line))
        .collect();

    Some([&[first], &rest[..]].concat().join("\n"))
}

/// The subcommand WORD is a slip of (its first 3 letters, a length 1 off at most).
pub(crate) fn near_command(word: &str) -> Option<&'static str> {
    USAGE
        .lines()
        .filter_map(|line| line.trim().strip_prefix("codehead ")?.split_whitespace().next())
        .filter(|name| !name.starts_with(['-', '[']))
        .find(|name| word.get(..3) == name.get(..3) && word.len().abs_diff(name.len()) <= 1)
}

/// `codehead help [command | all]`.
pub(crate) fn print_help(topic: Option<&str>) -> ! {
    match topic {
        None => println!("{USAGE}"),
        Some("all") => println!("{USAGE}\n\n{MANUAL}"),
        Some(command) => match help_of(command) {
            Some(text) => println!("{text}"),
            None => fail(&format!("0 command {command} · all of them: codehead help"), 2),
        },
    }

    std::process::exit(0)
}

#[cfg(test)]
#[path = "usage_tests.rs"]
mod tests;
