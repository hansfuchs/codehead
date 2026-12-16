use super::{Path, PathBuf, theme};

/// Share the files of FILES under HOME (the home repo): `git add` + `git commit` of only those
/// paths (message: notes of TITLE), then a push in the background when the branch has an
/// upstream. Ok(what happened).
pub(crate) fn share(home: &Path, files: &[PathBuf], title: &str) -> Result<String, String> {
    let rel: Vec<String> = files
        .iter()
        .filter_map(|path| path.strip_prefix(home).ok())
        .map(|relative| relative.display().to_string())
        .collect();
    if rel.is_empty() {
        return Err("0 home repo files in this thread".into());
    }

    let git = |args: &[&str]| crate::infra::git::run(home, args, None, None);

    let mut add = vec!["add", "--"];

    add.extend(rel.iter().map(String::as_str));
    git(&add)?;
    let mut args = vec!["diff", "--cached", "--name-only", "--"];

    args.extend(rel.iter().map(String::as_str));
    let staged = git(&args)?;
    if staged.trim().is_empty() {
        return Ok("home repo: 0 changes to share".into());
    }

    let msg = format!("notes: {}", title.lines().next().unwrap_or("thread"));
    let mut commit = vec!["commit", "-q", "-m", &msg, "--"];

    commit.extend(rel.iter().map(String::as_str));
    git(&commit)?;
    let committed = crate::domain::naming::counted(staged.lines().count(), "file");

    if git(&["rev-parse", "--abbrev-ref", "@{u}"]).is_ok() {
        // off the UI thread, 0 prompt on the terminal, reaped
        let home = home.to_path_buf();

        std::thread::spawn(move || crate::infra::git::run(&home, &["push", "-q"], None, None));

        Ok(format!("home repo: {committed} committed, pushing"))
    } else {
        Ok(format!("home repo: {committed} committed (0 upstream: 0 push)"))
    }
}
/// yazi's config dir owned by codehead: a theme from the palette (0 change to ~/.config/yazi).
pub(crate) fn yazi_config() -> PathBuf {
    let dir = crate::infra::config::home().join(".cache/codehead/yazi");
    let _ = std::fs::create_dir_all(&dir);
    let hex = |color| theme::hex(color);
    let palette = theme::pal();
    let theme_toml = format!(
        "[mgr]\ncwd = {{ fg = \"{acc}\" }}\nhovered = {{ fg = \"{on}\", bg = \"{acc}\" }}\npreview_hovered = {{ underline = true }}\nborder_style = {{ fg = \"{line}\" }}\n\n[status]\nsep_left = {{ open = \"\", close = \"\" }}\nsep_right = {{ open = \"\", close = \"\" }}\n\n[mode]\nnormal_main = {{ fg = \"{on}\", bg = \"{acc}\", bold = true }}\nnormal_alt = {{ fg = \"{acc}\", bg = \"{panel}\" }}\n",
        acc = hex(palette.accent),
        on = hex(palette.on_accent),
        line = hex(palette.overlay0),
        panel = hex(palette.surface0)
    );
    let _ = std::fs::write(dir.join("theme.toml"), theme_toml);

    // enter on a file: pick it (back to codehead), as yazi.nvim does
    let _ = std::fs::write(
        dir.join("keymap.toml"),
        "[[mgr.prepend_keymap]]\non = \"<Enter>\"\nrun = \"open\"\ndesc = \"pick: back to codehead\"\n",
    );

    dir
}
/// The yazi command for TARGET (a dir, or a file to reveal): argv, env, the chooser file.
pub(crate) fn yazi_cmd(target: &Path) -> (Vec<String>, Vec<(String, String)>, PathBuf) {
    // the run dir (0700): 0 other user swaps the pick in a shared temp dir
    // temp dir: only when 0 run dir; the chooser goes before yazi writes it
    let dir = crate::engine::ensure_run_dir().unwrap_or_else(|_| std::env::temp_dir());
    let chooser = dir.join(format!("yazi-{}", std::process::id()));
    let _ = std::fs::remove_file(&chooser);
    let argv = vec![
        "yazi".to_string(),
        target.display().to_string(),
        format!("--chooser-file={}", chooser.display()),
    ];

    (
        argv,
        vec![("YAZI_CONFIG_HOME".into(), yazi_config().display().to_string())],
        chooser,
    )
}
