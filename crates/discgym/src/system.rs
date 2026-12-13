// SPDX-License-Identifier: MIT OR Apache-2.0
//! System integration on Linux: the files open-discgym installs outside its own folder
//! (today only the udev rule), shared by `discgym system` and the "System" section of the
//! live view window.
//!
//! - [`ITEMS`] lists the system files. Each item's content is embedded in the binary, so
//!   release users need nothing but the program. Installed files start with the line
//!   `# Managed by open-discgym (discgym system install). ...`; an installed file is "up to date" when it equals the embedded text.
//! - [`status`] checks the items and the board node; [`plan_install`] and
//!   [`plan_uninstall`] turn that into a [`Plan`]: files to stage in a private temp folder
//!   and the commands to run as root. The program itself never runs as root: the CLI runs
//!   every command with `sudo`, the window runs the whole plan as one `pkexec /bin/sh -c`.
//! - [`Env`] holds the system root, the sysfs folder and whether hooks run, so tests run
//!   in a temp folder without root.

use std::fmt::Write as _;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// What to run after an item changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hook {
    /// Reload the udev rules and apply them to a plugged-in board (no re-plug needed).
    UdevReload,
}

impl Hook {
    fn commands(self) -> Vec<Vec<String>> {
        match self {
            Hook::UdevReload => vec![
                args(&["udevadm", "control", "--reload-rules"]),
                args(&[
                    "udevadm",
                    "trigger",
                    "--action=change",
                    "--subsystem-match=hidraw",
                    "--subsystem-match=usb",
                ]),
            ],
        }
    }
}

/// One file open-discgym installs on the system.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Item {
    /// Short name for people, e.g. `udev-rule`.
    pub(crate) name: &'static str,
    /// Absolute path on the system.
    pub(crate) target: &'static str,
    /// The content to install (starts with the "Managed by open-discgym" line).
    pub(crate) content: &'static str,
    /// Paths older versions installed instead of `target`; removed by install and uninstall.
    pub(crate) legacy: &'static [&'static str],
    /// Run after the item was installed, updated or removed.
    pub(crate) hook: Hook,
}

/// The system files of this version. Add future items here.
pub(crate) const ITEMS: &[Item] = &[Item {
    name: "udev-rule",
    target: "/etc/udev/rules.d/70-mft-challenge-disc.rules",
    content: include_str!("../../../70-mft-challenge-disc.rules"),
    legacy: &[],
    hook: Hook::UdevReload,
}];

/// Where the system is: the real one, or a temp folder in tests.
#[derive(Debug, Clone)]
pub(crate) struct Env {
    /// Prefix of every target path (`/` on the real system).
    pub(crate) root: PathBuf,
    /// The sysfs folder of hidraw devices (`/sys/class/hidraw`).
    pub(crate) sys_hidraw: PathBuf,
    /// Run the hooks (udevadm); off in tests.
    pub(crate) hooks: bool,
}

impl Env {
    /// The real system.
    pub(crate) fn system() -> Self {
        Self {
            root: PathBuf::from("/"),
            sys_hidraw: PathBuf::from("/sys/class/hidraw"),
            hooks: true,
        }
    }

    fn path(&self, target: &str) -> PathBuf {
        self.root.join(target.trim_start_matches('/'))
    }
}

/// State of one installed file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    /// The file does not exist.
    Missing,
    /// The file equals the content of this version.
    UpToDate,
    /// The file differs from this version (older version or edited by hand).
    Outdated,
}

/// Status of one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ItemStatus {
    pub(crate) name: &'static str,
    pub(crate) target: &'static str,
    pub(crate) state: State,
    /// Legacy paths of this item that still exist.
    pub(crate) legacy_present: Vec<&'static str>,
}

impl ItemStatus {
    fn needs_action(&self) -> bool {
        self.state != State::UpToDate || !self.legacy_present.is_empty()
    }
}

/// Whether the board's hidraw node exists and this user may read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Board {
    /// No board in sysfs.
    NotPlugged,
    /// In sysfs, but the node does not exist (container or sandbox).
    NoNode(PathBuf),
    /// The node can be opened for reading.
    Readable(PathBuf),
    /// Opening fails with "permission denied".
    NotReadable(PathBuf),
    /// Opening fails for another reason.
    Error(PathBuf, String),
}

/// Result of [`status`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Report {
    pub(crate) items: Vec<ItemStatus>,
    pub(crate) board: Board,
}

impl Report {
    /// Something should be installed, updated or removed, or the board is not readable.
    pub(crate) fn needs_action(&self) -> bool {
        self.items.iter().any(ItemStatus::needs_action)
            || matches!(self.board, Board::NotReadable(_))
    }

    /// One line per item, legacy file and the board, for people.
    pub(crate) fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        for i in &self.items {
            out.push(match i.state {
                State::Missing => format!("{}: not installed ({})", i.name, i.target),
                State::UpToDate => format!("{}: up to date ({})", i.name, i.target),
                State::Outdated => format!(
                    "{}: outdated, differs from this version ({})",
                    i.name, i.target
                ),
            });
            for l in &i.legacy_present {
                out.push(format!("{}: legacy file present ({l})", i.name));
            }
        }
        let user = std::env::var("USER").unwrap_or_else(|_| "this user".into());
        out.push(match &self.board {
            Board::NotPlugged => "board: not plugged in".into(),
            Board::NoNode(n) => format!(
                "board: in sysfs, but {} does not exist (container or sandbox?)",
                n.display()
            ),
            Board::Readable(n) => format!("board: {}, readable by {user}", n.display()),
            Board::NotReadable(n) => format!(
                "board: {}, NOT readable by {user} (install; if installed, re-plug the board)",
                n.display()
            ),
            Board::Error(n, e) => format!("board: {}, cannot be opened: {e}", n.display()),
        });
        out
    }
}

/// Checks every item in `items` and the board.
pub(crate) fn status(env: &Env, items: &[Item]) -> Report {
    let items = items
        .iter()
        .map(|it| {
            let state = match std::fs::read(env.path(it.target)) {
                Err(_) => State::Missing,
                Ok(c) if c == it.content.as_bytes() => State::UpToDate,
                Ok(_) => State::Outdated,
            };
            let legacy_present = it
                .legacy
                .iter()
                .copied()
                .filter(|l| env.path(l).exists())
                .collect();
            ItemStatus {
                name: it.name,
                target: it.target,
                state,
                legacy_present,
            }
        })
        .collect();
    Report {
        items,
        board: board(&env.sys_hidraw),
    }
}

fn board(sys_hidraw: &Path) -> Board {
    let Some(node) = discgym_core::source::find_hidraw(sys_hidraw) else {
        return Board::NotPlugged;
    };
    if !node.exists() {
        return Board::NoNode(node);
    }
    match std::fs::File::open(&node) {
        Ok(_) => Board::Readable(node),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Board::NotReadable(node),
        Err(e) => {
            let e = e.to_string();
            Board::Error(node, e)
        }
    }
}

/// What an install or uninstall does: files to stage, then commands to run as root.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    /// One line per change, for people.
    pub(crate) notes: Vec<String>,
    /// Files to write (as the user) before the commands run: path in the stage folder,
    /// content.
    pub(crate) staged: Vec<(PathBuf, &'static str)>,
    /// The commands to run as root, in order.
    pub(crate) commands: Vec<Vec<String>>,
    /// The private temp folder of `staged` (removed afterwards).
    pub(crate) stage_dir: PathBuf,
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| (*s).to_owned()).collect()
}

fn path_arg(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// A fresh, not yet existing temp folder name for staged files.
pub(crate) fn new_stage_dir() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    std::env::temp_dir().join(format!("discgym-system-{}-{nanos}", std::process::id()))
}

fn add_hooks(plan: &mut Plan, env: &Env, hooks: &[Hook]) {
    if !env.hooks {
        return;
    }
    let mut seen: Vec<Hook> = Vec::new();
    for &h in hooks {
        if !seen.contains(&h) {
            seen.push(h);
            plan.commands.extend(h.commands());
        }
    }
}

/// Installs missing and outdated items and removes legacy files. Empty when nothing is
/// to do.
pub(crate) fn plan_install(env: &Env, items: &[Item], stage_dir: &Path) -> Plan {
    let mut plan = Plan {
        stage_dir: stage_dir.to_owned(),
        ..Plan::default()
    };
    let mut hooks = Vec::new();
    for (it, st) in items.iter().zip(status(env, items).items) {
        if st.state != State::UpToDate {
            let why = if st.state == State::Missing {
                "not installed"
            } else {
                "outdated"
            };
            plan.notes
                .push(format!("{}: installing {} ({why})", it.name, it.target));
            let staged = stage_dir.join(it.name);
            plan.commands.push(vec![
                "install".into(),
                "-D".into(),
                "-m".into(),
                "0644".into(),
                path_arg(&staged),
                path_arg(&env.path(it.target)),
            ]);
            plan.staged.push((staged, it.content));
            hooks.push(it.hook);
        }
        for l in &st.legacy_present {
            plan.notes
                .push(format!("{}: removing legacy file {l}", it.name));
            plan.commands
                .push(vec!["rm".into(), "-f".into(), path_arg(&env.path(l))]);
            hooks.push(it.hook);
        }
    }
    add_hooks(&mut plan, env, &hooks);
    plan
}

/// Removes every installed item and legacy file. Empty when nothing is installed.
pub(crate) fn plan_uninstall(env: &Env, items: &[Item]) -> Plan {
    let mut plan = Plan::default();
    let mut hooks = Vec::new();
    for (it, st) in items.iter().zip(status(env, items).items) {
        let mut paths = st.legacy_present.clone();
        if st.state != State::Missing {
            paths.insert(0, it.target);
        }
        for p in paths {
            plan.notes.push(format!("{}: removing {p}", it.name));
            plan.commands
                .push(vec!["rm".into(), "-f".into(), path_arg(&env.path(p))]);
            hooks.push(it.hook);
        }
    }
    add_hooks(&mut plan, env, &hooks);
    plan
}

/// Quotes `s` for a POSIX shell.
fn sh_quote(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:".contains(c))
    {
        s.to_owned()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// A command as one line, e.g. `sudo rm -f /etc/x`.
pub(crate) fn command_line(prefix: &[String], cmd: &[String]) -> String {
    prefix
        .iter()
        .chain(cmd)
        .map(|a| sh_quote(a))
        .collect::<Vec<_>>()
        .join(" ")
}

impl Plan {
    pub(crate) fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// The commands as one shell script (`set -e`, one command per line).
    pub(crate) fn script(&self) -> String {
        let mut s = String::from("set -e\n");
        for c in &self.commands {
            let _ = writeln!(s, "{}", command_line(&[], c));
        }
        s
    }

    /// Writes the staged files into a new private folder (mode 0700, as the user).
    fn stage(&self) -> Result<(), String> {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        if self.staged.is_empty() {
            return Ok(());
        }
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&self.stage_dir)
            .map_err(|e| format!("cannot create {}: {e}", self.stage_dir.display()))?;
        for (path, content) in &self.staged {
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path)
                .map_err(|e| format!("cannot create {}: {e}", path.display()))?;
            f.write_all(content.as_bytes())
                .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        }
        Ok(())
    }

    fn unstage(&self) {
        if !self.staged.is_empty() {
            let _ = std::fs::remove_dir_all(&self.stage_dir);
        }
    }

    /// Stages the files and runs every command with `prefix` (e.g. `sudo`), printing each
    /// one first. Stops at the first failing command.
    pub(crate) fn run_each(&self, prefix: &[String], out: &mut dyn Write) -> Result<(), String> {
        self.stage()?;
        let result = self.commands.iter().try_for_each(|c| {
            let _ = writeln!(out, "  $ {}", command_line(prefix, c));
            let _ = out.flush();
            let mut all = prefix.iter().chain(c);
            let program = all.next().ok_or("empty command")?;
            let status = Command::new(program)
                .args(all)
                .status()
                .map_err(|e| format!("cannot run {program}: {e}"))?;
            if status.success() {
                Ok(())
            } else {
                Err(format!("command failed ({status})"))
            }
        });
        self.unstage();
        result
    }

    /// Stages the files and runs the whole plan as one `<prefix> /bin/sh -c <script>`
    /// (e.g. `pkexec`, which then asks once). Returns the output of the commands.
    pub(crate) fn run_as_one(&self, prefix: &[String]) -> Result<String, String> {
        self.stage()?;
        let mut all = prefix.iter().map(String::as_str).chain(["/bin/sh", "-c"]);
        let program = all.next().unwrap_or("/bin/sh");
        let result = Command::new(program)
            .args(all)
            .arg(self.script())
            .output()
            .map_err(|e| format!("cannot run {program}: {e}"));
        self.unstage();
        let output = result?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        match output.status.code() {
            Some(0) => Ok(text),
            // pkexec: the dialog was dismissed or the password was wrong.
            Some(126 | 127) if program == "pkexec" => Err(format!(
                "not authorised (the password dialog was cancelled or failed){}{text}",
                if text.is_empty() { "" } else { ":\n" }
            )),
            _ => Err(format!("failed ({}):\n{text}", output.status)),
        }
    }
}

/// Whether `name` is an executable in `PATH`.
pub(crate) fn in_path(name: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::env::var_os("PATH").is_some_and(|p| {
        std::env::split_paths(&p).any(|d| {
            std::fs::metadata(d.join(name))
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
    })
}

/// Usage of `discgym system`.
pub(crate) const USAGE: &str =
    "usage: discgym system status                (what is installed; can this user read the board?)
       discgym system install [--dry-run]   (install or update the udev rule; asks for sudo)
       discgym system uninstall [--dry-run] (remove it again; asks for sudo)";

/// `discgym system <args>` on `env` with `items`; privileged commands get `prefix`
/// (`sudo`). Returns the exit code: 0 ok, 1 action needed or failed, 64 usage.
pub(crate) fn run_cli(
    env: &Env,
    items: &[Item],
    args: &[&str],
    prefix: &[String],
    out: &mut dyn Write,
) -> u8 {
    let (action, dry) = match args {
        ["status"] => {
            let report = status(env, items);
            for l in report.lines() {
                let _ = writeln!(out, "{l}");
            }
            if report.needs_action() {
                let _ = writeln!(out, "Action needed: run `discgym system install`.");
                return 1;
            }
            return 0;
        }
        [a @ ("install" | "uninstall")] => (*a, false),
        [a @ ("install" | "uninstall"), "--dry-run"] => (*a, true),
        _ => {
            let _ = writeln!(out, "{USAGE}");
            return 64;
        }
    };
    let plan = if action == "install" {
        plan_install(env, items, &new_stage_dir())
    } else {
        plan_uninstall(env, items)
    };
    if plan.is_empty() {
        let _ = writeln!(
            out,
            "{}",
            if action == "install" {
                "Everything is up to date; nothing to do."
            } else {
                "Nothing installed; nothing to do."
            }
        );
        return 0;
    }
    for n in &plan.notes {
        let _ = writeln!(out, "{n}");
    }
    if dry {
        for c in &plan.commands {
            let _ = writeln!(out, "  $ {}", command_line(prefix, c));
        }
        let _ = writeln!(out, "Dry run: nothing was changed.");
        return 0;
    }
    match plan.run_each(prefix, out) {
        Ok(()) => {
            if action == "uninstall" {
                let _ = writeln!(
                    out,
                    "Done. Access already granted to a plugged-in board may stay until it is re-plugged."
                );
            } else {
                let _ = writeln!(out, "Done. Check with: discgym system status");
            }
            0
        }
        Err(e) => {
            let _ = writeln!(out, "discgym: {e}");
            1
        }
    }
}

/// `discgym system <args>` on the real system, with `sudo`.
pub(crate) fn cli(args: &[&str]) -> ExitCode {
    let code = run_cli(
        &Env::system(),
        ITEMS,
        args,
        &["sudo".to_owned()],
        &mut std::io::stdout(),
    );
    ExitCode::from(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANAGED_HEADER: &str =
        "# Managed by open-discgym (discgym system install). Do not edit; changes are overwritten.";
    const LEGACY: &str = "/etc/udev/rules.d/99-old-discgym.rules";

    /// A temp folder that is removed at the end of the test.
    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir()
                .join(format!("discgym-test-system-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(p.join("sys")).unwrap();
            Self(p)
        }
        fn env(&self) -> Env {
            Env {
                root: self.0.join("root"),
                sys_hidraw: self.0.join("sys"),
                hooks: false,
            }
        }
        fn target(&self) -> PathBuf {
            self.env().path(ITEMS[0].target)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn cli(env: &Env, items: &[Item], a: &[&str]) -> (u8, String) {
        let mut out = Vec::new();
        let code = run_cli(env, items, a, &[], &mut out);
        (code, String::from_utf8(out).unwrap())
    }

    fn with_legacy() -> [Item; 1] {
        [Item {
            legacy: &[LEGACY],
            ..ITEMS[0]
        }]
    }

    #[test]
    fn embedded_rule_is_managed() {
        assert!(ITEMS[0].content.starts_with(MANAGED_HEADER));
        assert!(ITEMS[0].content.contains("17b5"));
    }

    #[test]
    fn install_status_outdated_uninstall() {
        let t = Tmp::new("cycle");
        let env = t.env();
        let (code, out) = cli(&env, ITEMS, &["status"]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("udev-rule: not installed"), "{out}");
        assert!(out.contains("board: not plugged in"), "{out}");

        let (code, out) = cli(&env, ITEMS, &["install"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("$ install -D -m 0644"), "{out}");
        assert_eq!(
            std::fs::read_to_string(t.target()).unwrap(),
            ITEMS[0].content
        );
        assert_eq!(cli(&env, ITEMS, &["status"]).0, 0);
        assert!(cli(&env, ITEMS, &["install"]).1.contains("nothing to do"));

        // An older version (or a hand edit) is reported and replaced.
        std::fs::write(t.target(), "# old version\n").unwrap();
        let (code, out) = cli(&env, ITEMS, &["status"]);
        assert_eq!(code, 1);
        assert!(out.contains("outdated"), "{out}");
        assert!(cli(&env, ITEMS, &["install"]).1.contains("(outdated)"));
        assert_eq!(status(&env, ITEMS).items[0].state, State::UpToDate);

        let (code, out) = cli(&env, ITEMS, &["uninstall"]);
        assert_eq!(code, 0, "{out}");
        assert!(!t.target().exists());
        assert!(cli(&env, ITEMS, &["uninstall"]).1.contains("nothing to do"));
    }

    #[test]
    fn legacy_files_are_reported_and_removed() {
        let t = Tmp::new("legacy");
        let env = t.env();
        let items = with_legacy();
        let legacy = env.path(LEGACY);
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, "# old\n").unwrap();
        let (code, out) = cli(&env, &items, &["status"]);
        assert_eq!(code, 1);
        assert!(
            out.contains(&format!("legacy file present ({LEGACY})")),
            "{out}"
        );

        assert_eq!(cli(&env, &items, &["install"]).0, 0);
        assert!(!legacy.exists());
        assert!(t.target().exists());
        assert_eq!(cli(&env, &items, &["status"]).0, 0);

        // Uninstall also removes a legacy file that came back.
        std::fs::write(&legacy, "# old\n").unwrap();
        assert_eq!(cli(&env, &items, &["uninstall"]).0, 0);
        assert!(!legacy.exists() && !t.target().exists());
    }

    #[test]
    fn dry_run_changes_nothing() {
        let t = Tmp::new("dry");
        let env = t.env();
        let mut out = Vec::new();
        let code = run_cli(
            &env,
            ITEMS,
            &["install", "--dry-run"],
            &["sudo".into()],
            &mut out,
        );
        let out = String::from_utf8(out).unwrap();
        assert_eq!(code, 0);
        assert!(out.contains("$ sudo install -D -m 0644"), "{out}");
        assert!(out.contains("Dry run"), "{out}");
        assert!(!t.target().exists());

        assert_eq!(cli(&env, ITEMS, &["install"]).0, 0);
        let (code, out) = cli(&env, ITEMS, &["uninstall", "--dry-run"]);
        assert_eq!(code, 0);
        assert!(out.contains("$ rm -f"), "{out}");
        assert!(t.target().exists());
    }

    #[test]
    fn usage_errors() {
        let t = Tmp::new("usage");
        for a in [&[][..], &["install", "--force"], &["frobnicate"]] {
            let (code, out) = cli(&t.env(), ITEMS, a);
            assert_eq!(code, 64);
            assert!(out.contains("discgym system status"));
        }
    }

    #[test]
    fn hooks_run_once_and_only_after_changes() {
        let t = Tmp::new("hooks");
        let env = Env {
            hooks: true,
            ..t.env()
        };
        let two = [
            ITEMS[0],
            Item {
                name: "other",
                target: "/etc/udev/rules.d/71-other.rules",
                ..ITEMS[0]
            },
        ];
        let plan = plan_install(&env, &two, Path::new("/tmp/stage"));
        let udevadm = |p: &Plan| p.commands.iter().filter(|c| c[0] == "udevadm").count();
        assert_eq!(plan.commands.len(), 4);
        assert_eq!(udevadm(&plan), 2);
        assert_eq!(plan.commands[2][1], "control");
        assert_eq!(plan.staged.len(), 2);
        assert!(plan_uninstall(&env, &two).is_empty());
    }

    #[test]
    fn script_quotes_arguments() {
        let plan = Plan {
            commands: vec![args(&["rm", "-f", "/tmp/a b/it's"])],
            ..Plan::default()
        };
        assert_eq!(plan.script(), "set -e\nrm -f '/tmp/a b/it'\\''s'\n");
        assert_eq!(
            command_line(
                &["sudo".into()],
                &args(&["udevadm", "trigger", "--action=change"])
            ),
            "sudo udevadm trigger --action=change"
        );
    }

    #[test]
    fn run_as_one_installs_with_a_single_shell() {
        let t = Tmp::new("one");
        let env = t.env();
        let plan = plan_install(&env, ITEMS, &t.0.join("stage"));
        plan.run_as_one(&[]).unwrap();
        assert_eq!(status(&env, ITEMS).items[0].state, State::UpToDate);
        assert!(!t.0.join("stage").exists(), "stage folder is removed");
        let err = Plan {
            commands: vec![args(&["false"])],
            ..Plan::default()
        }
        .run_as_one(&[])
        .unwrap_err();
        assert!(err.starts_with("failed"), "{err}");
    }

    #[test]
    fn board_states() {
        let t = Tmp::new("board");
        assert_eq!(board(&t.0.join("sys")), Board::NotPlugged);
        let dev = t.0.join("sys/hidraw42/device");
        std::fs::create_dir_all(&dev).unwrap();
        std::fs::write(dev.join("uevent"), "HID_ID=0003:000017B5:00000010\n").unwrap();
        // The sysfs copy points to /dev/hidraw42, which does not exist here.
        let b = board(&t.0.join("sys"));
        let report = Report {
            items: vec![],
            board: b.clone(),
        };
        if b == Board::NoNode(PathBuf::from("/dev/hidraw42")) {
            assert!(!report.needs_action());
            assert!(report.lines()[0].contains("does not exist"));
        }
        let denied = Report {
            items: vec![],
            board: Board::NotReadable("/dev/hidraw7".into()),
        };
        assert!(denied.needs_action());
        assert!(denied.lines()[0].contains("NOT readable"));
    }
}
