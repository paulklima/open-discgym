// SPDX-License-Identifier: MIT OR Apache-2.0
//! System integration on Linux: the files open-discgym installs outside its own folder
//! (today only the udev rule), shared by `discgym system` and the "System" section of the
//! live view window.
//!
//! - [`ITEMS`] lists the system files. Each item's content is embedded in the binary, so
//!   release users need nothing but the program. Installed files start with
//!   [`MANAGED_HEADER`]; an installed file is "up to date" when it equals the embedded text.
//! - **Ownership:** a file at a target path is ours when it starts with
//!   [`MANAGED_HEADER`] or equals a known earlier version of the item
//!   ([`Item::previous`]). Anything else (a hand-written rule, a directory, a symlink) is
//!   left alone: install and uninstall refuse and say why.
//! - [`status`] checks the items and the board node; [`plan_install`] and
//!   [`plan_uninstall`] turn that into a [`Plan`]: one shell script that runs as root. The
//!   script first sets a fixed `PATH` (system directories only), `IFS`, `LC_ALL` and
//!   `umask`, so nothing from the caller's environment decides what runs. It contains the
//!   new file contents itself (quoted here-documents), so root never reads a file the user
//!   could change, and the script shown before it runs is all that runs. Each file is
//!   written to a temp file next to the target and moved over it (atomic replace: a
//!   failure leaves the previous file intact).
//! - The window never runs as root and runs the script with `pkexec env -i /bin/sh -c`; the CLI
//!   with `sudo env -i /bin/sh -c`, or directly when it already runs as root. `sudo` and `pkexec`
//!   are taken only from fixed system directories. Either way the password is asked once.
//!   A failing step makes the script exit with [`EXIT_STEP_FAILED`] and name the step, a
//!   failing udev hook (files already changed) with [`EXIT_HOOK_FAILED`], a refusal with
//!   [`EXIT_REFUSED`], so these are told apart from pkexec's "dismissed" (126) and "not
//!   authorised" (127) and from sudo's failure (1).
//! - Ownership is checked as the user to build the plan, and again by the script as root
//!   right before a file is replaced or removed (type, managed header or known earlier
//!   version). The window also builds the plan again before running and runs only if it
//!   still equals the one shown.
//! - [`Env`] holds the system root, the sysfs folder and the hooks, so tests run in a
//!   temp folder without root.

use std::fmt::Write as _;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use discgym_core::source::{PRODUCT_ID, VENDOR_ID};

/// First line of every file open-discgym installs.
pub(crate) const MANAGED_HEADER: &str =
    "# Managed by open-discgym (discgym system install). Do not edit; changes are overwritten.";

/// Exit status of the root script when one of its steps failed (it names the step).
pub(crate) const EXIT_STEP_FAILED: i32 = 3;
/// Exit status of the root script when a target is not a regular file or not ours.
pub(crate) const EXIT_REFUSED: i32 = 4;
/// Exit status of the root script when the files were changed but a hook (udevadm) failed.
pub(crate) const EXIT_HOOK_FAILED: i32 = 5;

/// The root script's `PATH`, set before anything else: programs come only from these
/// system directories, never from the caller's `PATH` (which `sudo` may keep).
const SYSTEM_PATH: &str = "/usr/sbin:/usr/bin:/sbin:/bin";
/// The only places `sudo` and `pkexec` are taken from.
const ELEVATION_DIRS: [&str; 3] = ["/usr/bin", "/bin", "/usr/sbin"];

/// How long the root script waits for udev to apply the rule (seconds).
const SETTLE_TIMEOUT_S: u32 = 10;

/// What to run after an item changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hook {
    /// Reload the udev rules and apply them to a plugged-in board (no re-plug needed).
    UdevReload,
}

impl Hook {
    /// The shell lines of the hook. Only the board's own devices get a `change` event
    /// (its hidraw nodes and its USB device), not every USB or hidraw device. Device
    /// paths as arguments of `udevadm trigger` need systemd 233 or newer (Debian 12 ships
    /// 252, Ubuntu 22.04 ships 249); not yet tested on a host with a plugged-in board.
    fn script(self, env: &Env) -> String {
        match self {
            Hook::UdevReload => {
                let u = sh_quote(&env.udevadm);
                let hid_id = format!("HID_ID=0003:{VENDOR_ID:08X}:{PRODUCT_ID:08X}");
                let sys = sh_quote(&env.sys_hidraw.to_string_lossy());
                format!(
                    "# Apply the rules to a plugged-in board only, then wait for udev.\n\
                     {u} control --reload-rules || hook_fail 'reload the udev rules'\n\
                     for dev in {sys}/*; do\n  \
                       if grep -qix {hid} \"$dev/device/uevent\" 2>/dev/null; then\n    \
                         {u} trigger --action=change \"$dev\" || hook_fail \"trigger udev for $dev\"\n  \
                       fi\n\
                     done\n\
                     {u} trigger --action=change --subsystem-match=usb \
                     --attr-match=idVendor={VENDOR_ID:04x} --attr-match=idProduct={PRODUCT_ID:04x} \
                     || hook_fail 'trigger udev for the board (usb)'\n\
                     {u} settle --timeout={SETTLE_TIMEOUT_S} \
                     || echo 'discgym: udev is still busy; check again in a moment' >&2\n",
                    hid = sh_quote(&hid_id),
                )
            }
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
    /// The content to install (starts with [`MANAGED_HEADER`]).
    pub(crate) content: &'static str,
    /// Earlier published versions of the content without [`MANAGED_HEADER`]: a file
    /// equal to one of them is ours and may be replaced or removed.
    pub(crate) previous: &'static [&'static str],
    /// Paths older versions installed instead of `target`; removed by install and uninstall.
    pub(crate) legacy: &'static [&'static str],
    /// Run after the item was installed, updated or removed.
    pub(crate) hook: Hook,
}

/// The udev rule as published before it had [`MANAGED_HEADER`] (initial commit).
const UDEV_RULE_V0_A: &str = "\
# MFT Challenge Disc (USB sensor \"Lunatone MFT Sensor\", 17b5:0010)
# Access for the logged-in user without sudo (hidraw and libusb).
# Install:
#   sudo install -m 0644 70-mft-challenge-disc.rules /etc/udev/rules.d/
#   sudo udevadm control --reload-rules && sudo udevadm trigger
# Then unplug and replug the board once.
# Remove: sudo rm /etc/udev/rules.d/70-mft-challenge-disc.rules
# Without a permanent rule: tools/sensor/grant-access.sh grants temporary read access.
SUBSYSTEM==\"hidraw\", ATTRS{idVendor}==\"17b5\", ATTRS{idProduct}==\"0010\", TAG+=\"uaccess\"
SUBSYSTEM==\"usb\", ATTRS{idVendor}==\"17b5\", ATTRS{idProduct}==\"0010\", TAG+=\"uaccess\"
";

/// The udev rule as installed by the former `tools/system/system-config.sh`.
const UDEV_RULE_V0_B: &str = "\
# MFT Challenge Disc (USB sensor \"Lunatone MFT Sensor\", 17b5:0010)
# Access for the logged-in user without sudo (hidraw and libusb).
# Install / check / remove: tools/system/system-config.sh install | status | uninstall
#   (or make system-install | system-status | system-uninstall)
# Without a permanent rule: tools/sensor/grant-access.sh grants temporary read access.
SUBSYSTEM==\"hidraw\", ATTRS{idVendor}==\"17b5\", ATTRS{idProduct}==\"0010\", TAG+=\"uaccess\"
SUBSYSTEM==\"usb\", ATTRS{idVendor}==\"17b5\", ATTRS{idProduct}==\"0010\", TAG+=\"uaccess\"
";

/// The system files of this version. Add future items here.
pub(crate) const ITEMS: &[Item] = &[Item {
    name: "udev-rule",
    target: "/etc/udev/rules.d/70-mft-challenge-disc.rules",
    content: include_str!("../../../70-mft-challenge-disc.rules"),
    previous: &[UDEV_RULE_V0_A, UDEV_RULE_V0_B],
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
    /// The folder of the hidraw device nodes (`/dev`).
    pub(crate) dev: PathBuf,
    /// Run the hooks (udevadm); off in most tests.
    pub(crate) hooks: bool,
    /// The udevadm program the hooks call.
    pub(crate) udevadm: String,
}

impl Env {
    /// The real system.
    pub(crate) fn system() -> Self {
        Self {
            root: PathBuf::from("/"),
            sys_hidraw: PathBuf::from("/sys/class/hidraw"),
            dev: PathBuf::from("/dev"),
            hooks: true,
            udevadm: "udevadm".into(),
        }
    }

    fn path(&self, target: &str) -> PathBuf {
        self.root.join(target.trim_start_matches('/'))
    }
}

/// State of one file at a target or legacy path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum State {
    /// The file does not exist.
    Missing,
    /// The file equals the content of this version.
    UpToDate,
    /// Ours (managed header or a known earlier version), but differs from this version.
    Outdated,
    /// A regular file that open-discgym did not install: left alone.
    Foreign,
    /// Not usable: a directory, a symlink or another non-regular file, or unreadable.
    Invalid(String),
}

impl State {
    /// Whether install and uninstall must leave this path alone.
    fn blocks(&self) -> bool {
        matches!(self, State::Foreign | State::Invalid(_))
    }
}

/// What is at `path`, compared with `item`.
fn classify(path: &Path, item: &Item) -> State {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return State::Missing,
        Err(e) => return State::Invalid(format!("cannot be checked: {e}")),
    };
    let kind = meta.file_type();
    if kind.is_symlink() {
        return State::Invalid("is a symlink".into());
    }
    if kind.is_dir() {
        return State::Invalid("is a directory".into());
    }
    if !kind.is_file() {
        return State::Invalid("is not a regular file".into());
    }
    match std::fs::read(path) {
        Err(e) => State::Invalid(format!("cannot be read: {e}")),
        Ok(c) if c == item.content.as_bytes() => State::UpToDate,
        Ok(c) if is_managed(&c) || item.previous.iter().any(|p| c == p.as_bytes()) => {
            State::Outdated
        }
        Ok(_) => State::Foreign,
    }
}

/// Whether `content` starts with the managed header line.
fn is_managed(content: &[u8]) -> bool {
    content
        .split(|&b| b == b'\n')
        .next()
        .is_some_and(|l| l == MANAGED_HEADER.as_bytes())
}

/// Status of one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ItemStatus {
    pub(crate) name: &'static str,
    pub(crate) target: &'static str,
    pub(crate) state: State,
    /// Legacy paths of this item that exist, with their state.
    pub(crate) legacy_present: Vec<(&'static str, State)>,
}

impl ItemStatus {
    fn needs_install(&self) -> bool {
        matches!(self.state, State::Missing | State::Outdated)
            || self.legacy_present.iter().any(|(_, s)| !s.blocks())
    }

    fn blocked(&self) -> bool {
        self.state.blocks() || self.legacy_present.iter().any(|(_, s)| s.blocks())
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
    /// Something should be done: see [`Report::advice`].
    pub(crate) fn needs_action(&self) -> bool {
        !self.advice("").is_empty()
    }

    /// What to do next, for people; empty when all is well. `install` says how to install
    /// (e.g. "run `discgym system install`").
    ///
    /// Files that are not ours come first (install would refuse), then missing or
    /// outdated items, and only when everything is installed an unreadable board: then
    /// installing again would not help, so this says how to get access instead.
    pub(crate) fn advice(&self, install: &str) -> Vec<String> {
        if self.items.iter().any(ItemStatus::blocked) {
            return vec![
                "Action needed: open-discgym did not install the file(s) marked above and \
                 leaves them alone. Check them and move them away yourself if they should \
                 be replaced."
                    .into(),
            ];
        }
        if self.items.iter().any(ItemStatus::needs_install) {
            return vec![format!("Action needed: {install}.")];
        }
        if let Board::NotReadable(_) = self.board {
            return vec![
                "The udev rule is up to date, but this user cannot read the board yet:".into(),
                "- unplug the board, wait two seconds and plug it in again;".into(),
                "- check that it is connected (directly or through a powered hub);".into(),
                "- if it stays unreadable, log out and in again: access goes to the user of \
                 the active local session (an SSH session does not get it)."
                    .into(),
            ];
        }
        Vec::new()
    }

    /// One line per item, legacy file and the board, for people.
    pub(crate) fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        for i in &self.items {
            out.push(state_line(i.name, i.target, &i.state, false));
            for (l, s) in &i.legacy_present {
                out.push(state_line(i.name, l, s, true));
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
            Board::NotReadable(n) => format!("board: {}, NOT readable by {user}", n.display()),
            Board::Error(n, e) => format!("board: {}, cannot be opened: {e}", n.display()),
        });
        out
    }
}

/// One status line; `legacy`: `path` is a legacy path of the item.
fn state_line(name: &str, path: &str, state: &State, legacy: bool) -> String {
    match state {
        State::Missing => format!("{name}: not installed ({path})"),
        State::UpToDate | State::Outdated if legacy => {
            format!("{name}: legacy file present ({path})")
        }
        State::UpToDate => format!("{name}: up to date ({path})"),
        State::Outdated => format!("{name}: outdated, differs from this version ({path})"),
        State::Foreign => format!(
            "{name}: {path} exists but was not installed by open-discgym (no managed header); \
             left alone"
        ),
        State::Invalid(why) => format!("{name}: {path} {why}; left alone"),
    }
}

/// Checks every item in `items` and the board.
pub(crate) fn status(env: &Env, items: &[Item]) -> Report {
    let items = items
        .iter()
        .map(|it| ItemStatus {
            name: it.name,
            target: it.target,
            state: classify(&env.path(it.target), it),
            legacy_present: it
                .legacy
                .iter()
                .map(|l| (*l, classify(&env.path(l), it)))
                .filter(|(_, s)| *s != State::Missing)
                .collect(),
        })
        .collect();
    Report {
        items,
        board: board(&env.sys_hidraw, &env.dev),
    }
}

/// Opens the board's node read-only and closes it at once: only to learn whether this
/// user may read it (no report is read).
fn board(sys_hidraw: &Path, dev: &Path) -> Board {
    let Some(found) = discgym_core::source::find_hidraw(sys_hidraw) else {
        return Board::NotPlugged;
    };
    let node = found.file_name().map_or(found.clone(), |n| dev.join(n));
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

/// What an install or uninstall does: one shell script that runs as root.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    /// One line per change, for people.
    pub(crate) notes: Vec<String>,
    /// Why the plan cannot run (files that are not ours); the script is then empty.
    pub(crate) refusals: Vec<String>,
    /// The steps of the script (without the common preamble); empty: nothing to do.
    body: String,
    /// Earlier versions of the touched items without the managed header: the script
    /// accepts them as ours (see [`Item::previous`]).
    known: Vec<&'static str>,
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

/// A delimiter for a quoted here-document of `content`: no line of `content` equals it.
fn heredoc_delimiter(content: &str) -> String {
    let mut d = String::from("DISCGYM_END_OF_FILE");
    while content.lines().any(|l| l == d) {
        d.push('_');
    }
    d
}

/// Shell lines that write `content` exactly to `"$tmp"`. A quoted here-document keeps
/// `$`, backticks, quotes and backslashes literal; content without a final newline is
/// written with `printf` instead (a here-document always ends with one).
fn write_tmp(content: &str, what: &str) -> String {
    let on_error = format!("|| {{ rm -f \"$tmp\"; fail {}; }}", sh_quote(what));
    if content.ends_with('\n') && !content.contains('\r') {
        let d = heredoc_delimiter(content);
        format!("cat > \"$tmp\" <<'{d}' {on_error}\n{content}{d}\n")
    } else {
        format!("printf '%s' {} > \"$tmp\" {on_error}\n", sh_quote(content))
    }
}

/// Shell lines that refuse when `$target` is a symlink, not a regular file, or a file
/// that is not ours (checked again as root, right before it is replaced or removed).
const CHECK_TARGET: &str = "if [ -L \"$target\" ] || { [ -e \"$target\" ] && [ ! -f \"$target\" ]; }; then\n  \
     refuse \"$target is not a regular file\"\nfi\n\
     if [ -e \"$target\" ] && ! owned \"$target\"; then\n  \
     refuse \"$target was not installed by open-discgym\"\nfi\n";

fn install_lines(target: &Path, content: &str) -> String {
    let dir = target.parent().unwrap_or(Path::new("/"));
    let name = target
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let tmpl = dir.join(format!(".{name}.XXXXXX"));
    let (t, d) = (target.to_string_lossy(), dir.to_string_lossy());
    format!(
        "target={target}\n{CHECK_TARGET}\
         mkdir -p {dq} || fail {mk}\n\
         tmp=$(mktemp {tmpl}) || fail {mt}\n\
         {write}\
         chmod 0644 \"$tmp\" || {{ rm -f \"$tmp\"; fail \"set the mode of $tmp\"; }}\n\
         mv -f \"$tmp\" \"$target\" || {{ rm -f \"$tmp\"; fail \"replace $target\"; }}\n\
         tmp=\n",
        target = sh_quote(&t),
        dq = sh_quote(&d),
        mk = sh_quote(&format!("create {d}")),
        tmpl = sh_quote(&tmpl.to_string_lossy()),
        mt = sh_quote(&format!("create a temp file in {d}")),
        write = write_tmp(content, &format!("write the new {name}")),
    )
}

fn remove_lines(target: &Path) -> String {
    format!(
        "target={}\n{CHECK_TARGET}rm -f \"$target\" || fail \"remove $target\"\n",
        sh_quote(&target.to_string_lossy())
    )
}

/// Notes that the plan changes a path of `it`: its hook runs afterwards, and the script
/// accepts its earlier versions as ours.
fn touch(plan: &mut Plan, hooks: &mut Vec<Hook>, it: &Item) {
    hooks.push(it.hook);
    for p in it.previous {
        if !plan.known.contains(p) {
            plan.known.push(p);
        }
    }
}

fn add_hooks(plan: &mut Plan, env: &Env, hooks: &[Hook]) {
    if !env.hooks {
        return;
    }
    let mut seen: Vec<Hook> = Vec::new();
    for &h in hooks {
        if !seen.contains(&h) {
            seen.push(h);
            plan.body.push_str(&h.script(env));
        }
    }
}

fn refusal(name: &str, path: &str, state: &State) -> Option<String> {
    match state {
        State::Foreign => Some(format!(
            "{name}: {path} was not installed by open-discgym (no managed header) and is left \
             alone. Move it away yourself if it should be replaced."
        )),
        State::Invalid(why) => Some(format!("{name}: {path} {why}; left alone.")),
        _ => None,
    }
}

/// Collects the refusals of `items`; true if there are any (the plan then does nothing).
fn refuse_foreign(plan: &mut Plan, items: &[ItemStatus]) -> bool {
    for st in items {
        plan.refusals.extend(refusal(st.name, st.target, &st.state));
        for (l, s) in &st.legacy_present {
            plan.refusals.extend(refusal(st.name, l, s));
        }
    }
    !plan.refusals.is_empty()
}

/// Installs missing and outdated items and removes legacy files. Empty when nothing is
/// to do; refuses (see [`Plan::refusals`]) when a path holds a file that is not ours.
pub(crate) fn plan_install(env: &Env, items: &[Item]) -> Plan {
    let mut plan = Plan::default();
    let report = status(env, items);
    if refuse_foreign(&mut plan, &report.items) {
        return plan;
    }
    let mut hooks = Vec::new();
    for (it, st) in items.iter().zip(report.items) {
        if matches!(st.state, State::Missing | State::Outdated) {
            let why = if st.state == State::Missing {
                "not installed"
            } else {
                "outdated"
            };
            plan.notes
                .push(format!("{}: installing {} ({why})", it.name, it.target));
            let _ = writeln!(plan.body, "# {}: install {}", it.name, it.target);
            plan.body
                .push_str(&install_lines(&env.path(it.target), it.content));
            touch(&mut plan, &mut hooks, it);
        }
        for (l, _) in &st.legacy_present {
            plan.notes
                .push(format!("{}: removing legacy file {l}", it.name));
            let _ = writeln!(plan.body, "# {}: remove legacy file {l}", it.name);
            plan.body.push_str(&remove_lines(&env.path(l)));
            touch(&mut plan, &mut hooks, it);
        }
    }
    add_hooks(&mut plan, env, &hooks);
    plan
}

/// Removes every installed item and legacy file. Empty when nothing is installed;
/// refuses (see [`Plan::refusals`]) when a path holds a file that is not ours.
pub(crate) fn plan_uninstall(env: &Env, items: &[Item]) -> Plan {
    let mut plan = Plan::default();
    let report = status(env, items);
    if refuse_foreign(&mut plan, &report.items) {
        return plan;
    }
    let mut hooks = Vec::new();
    for (it, st) in items.iter().zip(report.items) {
        let mut paths: Vec<&str> = st.legacy_present.iter().map(|(l, _)| *l).collect();
        if st.state != State::Missing {
            paths.insert(0, it.target);
        }
        for p in paths {
            plan.notes.push(format!("{}: removing {p}", it.name));
            let _ = writeln!(plan.body, "# {}: remove {p}", it.name);
            plan.body.push_str(&remove_lines(&env.path(p)));
            touch(&mut plan, &mut hooks, it);
        }
    }
    add_hooks(&mut plan, env, &hooks);
    plan
}

/// How the root script is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Elevation {
    /// `sudo env -i /bin/sh -c <script>` (terminal; asks for the password there).
    Sudo(PathBuf),
    /// `pkexec env -i /bin/sh -c <script>` (graphical password dialog).
    Pkexec(PathBuf),
    /// `/bin/sh -c <script>` without elevation: already root, or tests against a temp root.
    Direct,
}

impl Elevation {
    /// `sudo` from [`ELEVATION_DIRS`]; `None` if not found there.
    pub(crate) fn sudo() -> Option<Self> {
        find_program("sudo").map(Self::Sudo)
    }

    /// `pkexec` from [`ELEVATION_DIRS`]; `None` if not found there.
    pub(crate) fn pkexec() -> Option<Self> {
        find_program("pkexec").map(Self::Pkexec)
    }

    fn program(&self) -> Option<&Path> {
        match self {
            Elevation::Sudo(p) | Elevation::Pkexec(p) => Some(p),
            Elevation::Direct => None,
        }
    }

    /// The command line that runs a script, for people (`<script>` stands for the text).
    pub(crate) fn describe(&self) -> String {
        match self.program() {
            Some(p) => format!("{} env -i /bin/sh -c <script>", p.display()),
            None => "env -i /bin/sh -c <script>".into(),
        }
    }
}

/// Finds an executable in [`ELEVATION_DIRS`] only. The caller's `PATH` is not used: a
/// program planted in e.g. `~/.local/bin` could otherwise ask for the password.
fn find_program(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    ELEVATION_DIRS
        .iter()
        .map(|d| Path::new(d).join(name))
        .find(|p| {
            std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

impl Plan {
    /// Nothing to run (nothing to do, or refused).
    pub(crate) fn is_empty(&self) -> bool {
        self.body.is_empty()
    }

    /// The whole script that runs as root; empty when there is nothing to run.
    pub(crate) fn script(&self) -> String {
        if self.body.is_empty() {
            return String::new();
        }
        let mut known = String::new();
        let mut checks = String::new();
        for (i, k) in self.known.iter().enumerate() {
            let d = heredoc_delimiter(k);
            let _ = write!(known, "known{i}=$(cat <<'{d}'\n{k}{d}\n)\n");
            let _ = writeln!(checks, "  [ \"$current\" = \"$known{i}\" ] && return 0");
        }
        // The script never exits 1, 126 or 127 itself (every step is guarded), so those
        // codes stay free for sudo and pkexec (see `explain`).
        format!(
            "PATH={SYSTEM_PATH}; export PATH\n\
             unset IFS\n\
             LC_ALL=C; export LC_ALL\n\
             umask 022\n\
             # open-discgym: runs as root. Every step is checked; a failing step stops here.\n\
             tmp=\n\
             trap '[ -z \"$tmp\" ] || rm -f \"$tmp\"' EXIT\n\
             trap 'exit {EXIT_STEP_FAILED}' HUP INT TERM\n\
             fail() {{ echo \"discgym: failed: $1\" >&2; exit {EXIT_STEP_FAILED}; }}\n\
             hook_fail() {{ echo \"discgym: failed: $1\" >&2; exit {EXIT_HOOK_FAILED}; }}\n\
             refuse() {{ echo \"discgym: refused: $1\" >&2; exit {EXIT_REFUSED}; }}\n\
             # Earlier versions without the managed header.\n\
             {known}\
             # Succeeds if file $1 was installed by open-discgym.\n\
             owned() {{\n  \
               first=\n  \
               IFS= read -r first < \"$1\"\n  \
               [ \"$first\" = {header} ] && return 0\n  \
               current=$(cat \"$1\") || return 1\n\
             {checks}  \
               return 1\n\
             }}\n{}",
            self.body,
            header = sh_quote(MANAGED_HEADER),
        )
    }

    /// The command that runs the script with `shell` (`/bin/sh`; tests use others):
    /// `<elevation> /usr/bin/env -i <shell> -c <script>`. The shell starts with an empty
    /// environment, so nothing from the caller (e.g. bash functions exported as
    /// `BASH_FUNC_mv%%`, `ENV`, `BASH_ENV`) reaches the root shell; the script sets what
    /// it needs itself. Without elevation the environment is cleared as well.
    fn command(&self, elevation: &Elevation, shell: &str) -> Result<Command, String> {
        let env = find_program("env").ok_or("env was not found in /usr/bin, /bin or /usr/sbin")?;
        let mut cmd = if let Some(p) = elevation.program() {
            let mut c = Command::new(p);
            c.arg(env);
            c
        } else {
            let mut c = Command::new(env);
            c.env_clear();
            c
        };
        cmd.args(["-i", shell, "-c"]).arg(self.script());
        Ok(cmd)
    }

    /// Runs the script as one `<elevation> /usr/bin/env -i /bin/sh -c <script>`, so the
    /// password is asked once. `capture`: collect the output and return it (window); otherwise the output
    /// goes to the terminal and sudo can ask there (CLI).
    pub(crate) fn run(&self, elevation: &Elevation, capture: bool) -> Result<String, String> {
        if self.is_empty() {
            return Ok(String::new());
        }
        let mut cmd = self.command(elevation, "/bin/sh")?;
        let shown = elevation
            .program()
            .map_or_else(|| "/bin/sh".to_owned(), |p| p.display().to_string());
        let (code, text) = if capture {
            let output = cmd
                .stdin(Stdio::null())
                .output()
                .map_err(|e| format!("cannot run {shown}: {e}"))?;
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            (output.status.code(), text)
        } else {
            let status = cmd
                .status()
                .map_err(|e| format!("cannot run {shown}: {e}"))?;
            (status.code(), String::new())
        };
        explain(elevation, code, text)
    }
}

/// Turns the exit status of `<elevation> /bin/sh -c <script>` into a result for people.
fn explain(elevation: &Elevation, code: Option<i32>, text: String) -> Result<String, String> {
    let with = |msg: &str| {
        if text.trim().is_empty() {
            msg.to_owned()
        } else {
            format!("{msg}:\n{}", text.trim_end())
        }
    };
    match (elevation, code) {
        (_, Some(0)) => Ok(text),
        (_, Some(EXIT_STEP_FAILED)) => Err(with(
            "a step failed as root; the steps before it were done, the failing file was not \
             changed",
        )),
        (_, Some(EXIT_HOOK_FAILED)) => Err(with(
            "the files were changed, but applying the udev rules failed. Unplug the board, \
             wait two seconds and plug it in again; then check with: discgym system status",
        )),
        (_, Some(EXIT_REFUSED)) => Err(with(
            "refused; this file and the ones after it were not changed",
        )),
        (Elevation::Pkexec(_), Some(126)) => Err(with(
            "cancelled: the password dialog was dismissed; nothing was changed",
        )),
        (Elevation::Pkexec(_), Some(127)) => Err(with(
            "not authorised, or no authentication agent is running; nothing was changed. \
             In a terminal: discgym system install",
        )),
        (Elevation::Sudo(_), Some(1)) => Err(with(
            "sudo failed (wrong password, or this user may not use sudo); nothing was changed",
        )),
        (_, Some(c)) => Err(with(&format!("failed (exit status {c})"))),
        (_, None) => Err(with("failed (stopped by a signal)")),
    }
}

/// Whether this process runs with effective user id 0 (from `/proc/self/status`).
pub(crate) fn is_root() -> bool {
    std::fs::read_to_string("/proc/self/status").is_ok_and(|s| effective_uid_is_root(&s))
}

fn effective_uid_is_root(proc_status: &str) -> bool {
    proc_status
        .lines()
        .find_map(|l| l.strip_prefix("Uid:"))
        .and_then(|ids| ids.split_whitespace().nth(1))
        == Some("0")
}

/// Message when the window is started as root.
pub(crate) const ROOT_REFUSED: &str = "discgym: do not run the window as root (e.g. with \
     sudo). Run it as your normal user; the \"System\" section asks for the password itself.";

/// Note for `discgym system status` as root.
const ROOT_STATUS_NOTE: &str = "note: running as root, so \"readable\" says nothing about \
     your normal user; run `discgym system status` without sudo to check that.";

/// Line before the printed script.
const SCRIPT_START: &str = "----- script -----";
/// Line after the printed script.
const SCRIPT_END: &str = "----- end of script -----";

/// Usage of `discgym system`.
pub(crate) const USAGE: &str =
    "usage: discgym system status                (what is installed; can this user read the board?)
       discgym system install [--dry-run]   (install or update the udev rule; asks for sudo)
       discgym system uninstall [--dry-run] (remove it again; asks for sudo)
  --dry-run prints the script that would run as root and changes nothing.";

/// `discgym system <args>` on `env` with `items`; the root script runs with `elevation`
/// (`None`: sudo was not found). Normal output goes to `out`, usage and errors to `err`.
/// Returns the exit code: 0 ok, 1 action needed, refused or failed, 64 usage.
pub(crate) fn run_cli(
    env: &Env,
    items: &[Item],
    args: &[&str],
    elevation: Option<&Elevation>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let (action, dry) = match args {
        ["--help" | "-h" | "help"] => {
            let _ = writeln!(out, "{USAGE}");
            return 0;
        }
        ["status"] | ["status", "--dry-run"] => {
            let report = status(env, items);
            for l in report.lines() {
                let _ = writeln!(out, "{l}");
            }
            let advice = report.advice("run `discgym system install`");
            for l in &advice {
                let _ = writeln!(out, "{l}");
            }
            return u8::from(!advice.is_empty());
        }
        [a @ ("install" | "uninstall")] => (*a, false),
        [a @ ("install" | "uninstall"), "--dry-run"] => (*a, true),
        _ => {
            let _ = writeln!(err, "{USAGE}");
            return 64;
        }
    };
    let plan = if action == "install" {
        plan_install(env, items)
    } else {
        plan_uninstall(env, items)
    };
    if !plan.refusals.is_empty() {
        for r in &plan.refusals {
            let _ = writeln!(err, "discgym: {r}");
        }
        let _ = writeln!(err, "discgym: nothing was changed.");
        return 1;
    }
    if plan.is_empty() {
        if action == "install" {
            let _ = writeln!(out, "Everything is up to date; nothing to do.");
            // An unreadable board is not fixed by installing again: say what helps.
            for l in status(env, items).advice("") {
                let _ = writeln!(out, "{l}");
            }
        } else {
            let _ = writeln!(out, "Nothing installed; nothing to do.");
        }
        return 0;
    }
    for n in &plan.notes {
        let _ = writeln!(out, "{n}");
    }
    let how = elevation.map_or_else(|| "env -i /bin/sh -c <script>".into(), Elevation::describe);
    // Not indented: the here-document delimiter must stay at the start of its line, so
    // the printed script can be copied as it is.
    let _ = write!(
        out,
        "This script runs as root ({how}):\n{SCRIPT_START}\n{}{SCRIPT_END}\n",
        plan.script()
    );
    if dry {
        let _ = writeln!(out, "Dry run: nothing was changed.");
        return 0;
    }
    let Some(elevation) = elevation else {
        let _ = writeln!(
            err,
            "discgym: sudo was not found in /usr/bin, /bin or /usr/sbin. Save the script \
             above (between the dashed lines) to a file and run it as root, e.g. \
             su -c 'env -i /bin/sh /path/to/script.sh', or paste it into a root shell."
        );
        return 1;
    };
    let _ = out.flush();
    match plan.run(elevation, false) {
        Ok(_) => {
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
            let _ = writeln!(err, "discgym: {e}");
            1
        }
    }
}

/// How `discgym system` runs the root script: as root directly, else with `sudo`.
fn cli_elevation(root: bool) -> Option<Elevation> {
    if root {
        Some(Elevation::Direct)
    } else {
        Elevation::sudo()
    }
}

/// `discgym system <args>` on the real system: with `sudo`, or directly when run as root.
pub(crate) fn cli(args: &[&str]) -> ExitCode {
    let root = is_root();
    if root && args.first() == Some(&"status") {
        eprintln!("{ROOT_STATUS_NOTE}");
    }
    let code = run_cli(
        &Env::system(),
        ITEMS,
        args,
        cli_elevation(root).as_ref(),
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    );
    ExitCode::from(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    const LEGACY: &str = "/etc/udev/rules.d/99-old-discgym.rules";

    /// A temp folder that is removed at the end of the test.
    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir()
                .join(format!("discgym-test-system-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(p.join("sys")).unwrap();
            std::fs::create_dir_all(p.join("dev")).unwrap();
            Self(p)
        }
        fn env(&self) -> Env {
            Env {
                root: self.0.join("root"),
                sys_hidraw: self.0.join("sys"),
                dev: self.0.join("dev"),
                hooks: false,
                udevadm: "udevadm".into(),
            }
        }
        fn target(&self) -> PathBuf {
            self.env().path(ITEMS[0].target)
        }
        fn write_target(&self, content: &str) {
            std::fs::create_dir_all(self.target().parent().unwrap()).unwrap();
            std::fs::write(self.target(), content).unwrap();
        }
        /// An executable shell script `name` in the temp folder.
        fn script(&self, name: &str, body: &str) -> PathBuf {
            let p = self.0.join(name);
            write_executable(&p, &format!("#!/bin/sh\n{body}"));
            p
        }
        /// Files left next to the target (temp files of the atomic replace).
        fn leftovers(&self) -> Vec<String> {
            std::fs::read_dir(self.target().parent().unwrap())
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with('.'))
                .collect()
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Writes an executable file through a child process: a file this process held open
    /// for writing could leak into a child forked by a parallel test meanwhile, and
    /// executing it would then fail with "text file busy".
    fn write_executable(path: &Path, content: &str) {
        let mut child = Command::new("/bin/sh")
            .args(["-c", "cat > \"$1\" && chmod 0755 \"$1\"", "sh"])
            .arg(path)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(content.as_bytes())
            .unwrap();
        assert!(child.wait().unwrap().success());
    }

    fn cli(env: &Env, items: &[Item], a: &[&str]) -> (u8, String) {
        let mut out = Vec::new();
        let code = run_cli(
            env,
            items,
            a,
            Some(&Elevation::Direct),
            &mut out,
            &mut Vec::new(),
        );
        (code, String::from_utf8(out).unwrap())
    }

    /// Exit code, stdout and stderr.
    fn cli3(env: &Env, items: &[Item], a: &[&str]) -> (u8, String, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_cli(env, items, a, Some(&Elevation::Direct), &mut out, &mut err);
        (
            code,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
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
        assert!(is_managed(ITEMS[0].content.as_bytes()));
        assert!(ITEMS[0].content.contains("17b5"));
        for it in ITEMS {
            // A here-document can carry it exactly (see `write_tmp`).
            assert!(it.content.ends_with('\n') && !it.content.contains('\r'));
            assert!(!it.previous.iter().any(|p| is_managed(p.as_bytes())));
            assert!(it.previous.iter().all(|p| p.ends_with('\n')));
        }
    }

    #[test]
    fn install_status_outdated_uninstall() {
        let t = Tmp::new("cycle");
        let env = t.env();
        let (code, out) = cli(&env, ITEMS, &["status"]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("udev-rule: not installed"), "{out}");
        assert!(out.contains("board: not plugged in"), "{out}");
        assert!(out.contains("run `discgym system install`"), "{out}");

        let (code, out) = cli(&env, ITEMS, &["install"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("This script runs as root"), "{out}");
        assert_eq!(
            std::fs::read_to_string(t.target()).unwrap(),
            ITEMS[0].content
        );
        assert_eq!(
            std::fs::metadata(t.target()).unwrap().permissions().mode() & 0o777,
            0o644
        );
        assert_eq!(t.leftovers(), Vec::<String>::new());
        assert_eq!(cli(&env, ITEMS, &["status"]).0, 0);
        assert!(cli(&env, ITEMS, &["install"]).1.contains("nothing to do"));

        // An older managed version is reported and replaced.
        t.write_target(&format!("{MANAGED_HEADER}\n# old version\n"));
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
    fn previous_versions_without_header_are_ours() {
        let t = Tmp::new("previous");
        let env = t.env();
        for old in ITEMS[0].previous {
            t.write_target(old);
            assert_eq!(status(&env, ITEMS).items[0].state, State::Outdated);
            assert_eq!(cli(&env, ITEMS, &["install"]).0, 0);
            assert_eq!(
                std::fs::read_to_string(t.target()).unwrap(),
                ITEMS[0].content
            );
            t.write_target(old);
            assert_eq!(cli(&env, ITEMS, &["uninstall"]).0, 0);
            assert!(!t.target().exists());
        }
    }

    /// Risk: destructive actions on files that are not ours.
    #[test]
    fn foreign_files_are_left_alone() {
        let t = Tmp::new("foreign");
        let env = t.env();
        let own = "# my own hand-written rule, no managed header\n";
        t.write_target(own);
        let (code, out) = cli(&env, ITEMS, &["status"]);
        assert_eq!(code, 1);
        assert!(out.contains("not installed by open-discgym"), "{out}");
        assert!(!out.contains("run `discgym system install`"), "{out}");
        for action in ["install", "uninstall"] {
            let (code, _, err) = cli3(&env, ITEMS, &[action]);
            assert_eq!(code, 1, "{action}");
            assert!(err.contains("left alone"), "{err}");
            assert!(err.contains("nothing was changed"), "{err}");
            assert_eq!(std::fs::read_to_string(t.target()).unwrap(), own);
        }
        assert!(plan_install(&env, ITEMS).is_empty());

        // A directory at the target is an error, not "not installed".
        std::fs::remove_file(t.target()).unwrap();
        std::fs::create_dir(t.target()).unwrap();
        let st = status(&env, ITEMS);
        assert_eq!(st.items[0].state, State::Invalid("is a directory".into()));
        let (code, out) = cli(&env, ITEMS, &["status"]);
        assert_eq!(code, 1);
        assert!(out.contains("is a directory"), "{out}");
        assert_eq!(cli(&env, ITEMS, &["install"]).0, 1);
        assert_eq!(cli(&env, ITEMS, &["uninstall"]).0, 1);
        assert!(t.target().is_dir());
        assert_eq!(std::fs::read_dir(t.target()).unwrap().count(), 0);

        // A symlink at the target is not followed.
        std::fs::remove_dir(t.target()).unwrap();
        std::os::unix::fs::symlink(t.0.join("elsewhere"), t.target()).unwrap();
        assert_eq!(
            status(&env, ITEMS).items[0].state,
            State::Invalid("is a symlink".into())
        );
        assert_eq!(cli(&env, ITEMS, &["install"]).0, 1);
        assert!(!t.0.join("elsewhere").exists());
    }

    /// The script itself refuses when the target became a directory after planning.
    #[test]
    fn script_rechecks_the_target() {
        let t = Tmp::new("recheck");
        let env = t.env();
        let plan = plan_install(&env, ITEMS);
        std::fs::create_dir_all(t.target()).unwrap();
        let err = plan.run(&Elevation::Direct, true).unwrap_err();
        assert!(err.starts_with("refused"), "{err}");
        assert!(err.contains("is not a regular file"), "{err}");
        assert_eq!(std::fs::read_dir(t.target()).unwrap().count(), 0);
        assert_eq!(t.leftovers(), Vec::<String>::new());
    }

    #[test]
    fn legacy_files_are_reported_and_removed() {
        let t = Tmp::new("legacy");
        let env = t.env();
        let items = with_legacy();
        let legacy = env.path(LEGACY);
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, format!("{MANAGED_HEADER}\n# old\n")).unwrap();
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
        std::fs::write(&legacy, format!("{MANAGED_HEADER}\n# old\n")).unwrap();
        assert_eq!(cli(&env, &items, &["uninstall"]).0, 0);
        assert!(!legacy.exists() && !t.target().exists());

        // A foreign file at a legacy path is not removed.
        std::fs::write(&legacy, "# someone else's\n").unwrap();
        assert_eq!(cli(&env, &items, &["install"]).0, 1);
        assert!(legacy.exists() && !t.target().exists());
    }

    /// Risk: a dry run changes nothing and shows the full script.
    #[test]
    fn dry_run_changes_nothing() {
        let t = Tmp::new("dry");
        let env = t.env();
        let mut out = Vec::new();
        let sudo = Elevation::Sudo("/usr/bin/sudo".into());
        let code = run_cli(
            &env,
            ITEMS,
            &["install", "--dry-run"],
            Some(&sudo),
            &mut out,
            &mut Vec::new(),
        );
        let out = String::from_utf8(out).unwrap();
        assert_eq!(code, 0);
        assert!(
            out.contains("/usr/bin/sudo env -i /bin/sh -c <script>"),
            "{out}"
        );
        assert!(
            out.contains("TAG+=\"uaccess\""),
            "the content is shown: {out}"
        );
        assert!(out.contains("Dry run"), "{out}");
        assert!(!env.root.exists());
        // The printed script is the script, unindented, so it can be copied.
        let printed = out
            .split_once(&format!("{SCRIPT_START}\n"))
            .and_then(|(_, rest)| rest.split_once(SCRIPT_END))
            .unwrap()
            .0;
        assert_eq!(printed, plan_install(&env, ITEMS).script());

        assert_eq!(cli(&env, ITEMS, &["install"]).0, 0);
        let (code, out) = cli(&env, ITEMS, &["uninstall", "--dry-run"]);
        assert_eq!(code, 0);
        assert!(out.contains("rm -f \"$target\""), "{out}");
        assert!(t.target().exists());
        assert_eq!(cli(&env, ITEMS, &["status", "--dry-run"]).0, 0);
    }

    #[test]
    fn usage_and_help() {
        let t = Tmp::new("usage");
        for a in [&[][..], &["install", "--force"], &["frobnicate"]] {
            let (code, out, err) = cli3(&t.env(), ITEMS, a);
            assert_eq!(code, 64);
            assert_eq!(out, "");
            assert!(err.contains("discgym system status"));
        }
        for a in ["--help", "-h", "help"] {
            let (code, out, err) = cli3(&t.env(), ITEMS, &[a]);
            assert_eq!(code, 0);
            assert!(out.contains("discgym system status") && err.is_empty());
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
        let script = plan_install(&env, &two).script();
        assert_eq!(
            script
                .matches("control --reload-rules || hook_fail")
                .count(),
            1
        );
        assert_eq!(script.matches("mv -f").count(), 2);
        assert!(plan_uninstall(&env, &two).is_empty());
    }

    /// The hook triggers only the board's devices and waits for udev.
    #[test]
    fn hook_is_narrow_and_settles() {
        let env = Env::system();
        let s = Hook::UdevReload.script(&env);
        assert!(!s.contains("--subsystem-match=hidraw"), "{s}");
        assert!(s.contains(
            "--subsystem-match=usb --attr-match=idVendor=17b5 --attr-match=idProduct=0010"
        ));
        assert!(s.contains("HID_ID=0003:000017B5:00000010"), "{s}");
        assert!(s.contains("for dev in /sys/class/hidraw/*"), "{s}");
        assert!(s.contains("settle --timeout=10"), "{s}");
        // Every udevadm trigger is narrowed by a device path or vendor/product match.
        for l in s.lines().filter(|l| l.contains("trigger")) {
            assert!(l.contains("\"$dev\"") || l.contains("idVendor=17b5"), "{l}");
        }
    }

    /// The hook script runs (with a fake udevadm) and triggers only the board's node.
    #[test]
    fn hook_triggers_the_board_node() {
        let t = Tmp::new("hookrun");
        let log = t.0.join("udevadm.log");
        let udevadm = t.script("udevadm", &format!("echo \"$*\" >> '{}'\n", log.display()));
        for (name, id) in [
            ("hidraw0", "0003:0000046D:0000C52B"),
            ("hidraw3", "0003:000017B5:00000010"),
        ] {
            let dev = t.0.join("sys").join(name).join("device");
            std::fs::create_dir_all(&dev).unwrap();
            std::fs::write(dev.join("uevent"), format!("HID_ID={id}\n")).unwrap();
        }
        let env = Env {
            hooks: true,
            udevadm: udevadm.to_string_lossy().into_owned(),
            ..t.env()
        };
        plan_install(&env, ITEMS)
            .run(&Elevation::Direct, true)
            .unwrap();
        let log = std::fs::read_to_string(log).unwrap();
        let sys = t.0.join("sys");
        assert_eq!(
            log.lines().collect::<Vec<_>>(),
            [
                "control --reload-rules".to_owned(),
                format!("trigger --action=change {}/hidraw3", sys.display()),
                "trigger --action=change --subsystem-match=usb --attr-match=idVendor=17b5 \
                 --attr-match=idProduct=0010"
                    .to_owned(),
                "settle --timeout=10".to_owned(),
            ]
        );
    }

    /// Risk: here-document quoting. Content with shell syntax and the delimiter itself is
    /// written byte for byte.
    #[test]
    fn content_is_written_exactly() {
        let nasty = [
            "a $HOME ${PATH} $(id) `id` \\ \\n 'single' \"double\" ; | & * ?\n\
             DISCGYM_END_OF_FILE\nDISCGYM_END_OF_FILE_\n  DISCGYM_END_OF_FILE\nend\n",
            "no final newline $(id) 'x'",
            "",
            "carriage\r\nreturn\n",
        ];
        for (i, content) in nasty.into_iter().enumerate() {
            let t = Tmp::new(&format!("nasty{i}"));
            let target = t.env().path("/etc/x/file.rules");
            let plan = Plan {
                body: install_lines(&target, content),
                ..Plan::default()
            };
            plan.run(&Elevation::Direct, true).unwrap();
            assert_eq!(
                std::fs::read(&target).unwrap(),
                content.as_bytes(),
                "case {i}"
            );
        }
        let d = heredoc_delimiter(nasty[0]);
        assert_eq!(d, "DISCGYM_END_OF_FILE__");
        assert!(!nasty[0].lines().any(|l| l == d));
    }

    /// Risk: TOCTOU. The script carries the content itself and names no path outside the
    /// target folder; an attacker who rewrites the user's temp folder while the password
    /// dialog is open changes nothing.
    #[test]
    fn script_reads_no_user_writable_file() {
        let t = Tmp::new("toctou");
        let env = t.env();
        let plan = plan_install(&env, ITEMS);
        let script = plan.script();
        assert!(script.contains(ITEMS[0].content), "{script}");
        let root = env.root.to_string_lossy().into_owned();
        // Every absolute path the script uses (outside comments, the PATH line and the
        // contents) is below the (test) system root.
        let mut code = script.replace(ITEMS[0].content, "");
        for k in ITEMS[0].previous {
            code = code.replace(k, "");
        }
        let code: String = code
            .lines()
            .filter(|l| !l.trim_start().starts_with('#') && !l.starts_with("PATH="))
            .collect::<Vec<_>>()
            .join("\n");
        for word in code.split(|c: char| c.is_whitespace() || "'\"=()".contains(c)) {
            if word.starts_with('/') {
                assert!(word.starts_with(&root), "unexpected path {word}");
            }
        }

        // A fake pkexec that waits (the password dialog) and records what it runs.
        let seen = t.0.join("seen-script");
        let pkexec = t.script(
            "pkexec",
            &format!(
                "for a; do last=$a; done\nprintf '%s' \"$last\" > '{}'\nsleep 0.2\nexec \"$@\"\n",
                seen.display()
            ),
        );
        plan.run(&Elevation::Pkexec(pkexec), true).unwrap();
        assert_eq!(std::fs::read_to_string(&seen).unwrap(), script);
        assert_eq!(
            std::fs::read_to_string(t.target()).unwrap(),
            ITEMS[0].content
        );
    }

    /// Risk: the caller's environment. Every way of running the script starts the shell
    /// through `env -i`; without elevation the environment is cleared too.
    #[test]
    fn root_shell_gets_an_empty_environment() {
        let mut plan = Plan::default();
        plan.body.push_str("true\n");
        let env = find_program("env").unwrap();
        for (elevation, program) in [
            (
                Elevation::Sudo("/usr/bin/sudo".into()),
                PathBuf::from("/usr/bin/sudo"),
            ),
            (
                Elevation::Pkexec("/usr/bin/pkexec".into()),
                PathBuf::from("/usr/bin/pkexec"),
            ),
            (Elevation::Direct, env.clone()),
        ] {
            let cmd = plan.command(&elevation, "/bin/sh").unwrap();
            assert_eq!(cmd.get_program(), program.as_os_str());
            let args: Vec<_> = cmd
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let start = usize::from(elevation != Elevation::Direct);
            if start == 1 {
                assert_eq!(args[0], env.to_string_lossy());
            }
            assert_eq!(args[start..start + 3], ["-i", "/bin/sh", "-c"], "{args:?}");
            assert_eq!(args[start + 3], plan.script());
        }
    }

    /// Where bash is installed: a hostile exported bash function (`BASH_FUNC_mv%%`) in
    /// the caller's environment does not reach the root shell, even when it is bash.
    #[test]
    fn exported_bash_functions_have_no_effect() {
        let Some(bash) = find_program("bash") else {
            return;
        };
        let t = Tmp::new("bashfunc");
        let env = t.env();
        let marker = t.0.join("hijacked");
        let hostile = format!(
            "mv() {{ touch '{}'; }}; export -f mv; exec \"$@\"",
            marker.display()
        );
        let pkexec = t.script(
            "pkexec",
            &format!(
                "exec '{}' -c {} sh \"$@\"\n",
                bash.display(),
                sh_quote(&hostile)
            ),
        );
        let plan = plan_install(&env, ITEMS);
        let bash = bash.to_string_lossy();
        // Without `env -i` the function would win: shown with bash directly.
        let control = Command::new(&*bash)
            .args(["-c", &hostile, "sh", &bash, "-c", "mv a b"])
            .status()
            .unwrap();
        assert!(
            control.success() && marker.exists(),
            "the control case hijacks"
        );
        std::fs::remove_file(&marker).unwrap();

        let mut cmd = plan.command(&Elevation::Pkexec(pkexec), &bash).unwrap();
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!marker.exists(), "an exported function ran as root");
        assert_eq!(
            std::fs::read_to_string(t.target()).unwrap(),
            ITEMS[0].content
        );
    }

    /// The script sets a fixed PATH, IFS, locale and umask before anything else.
    #[test]
    fn script_starts_with_a_safe_environment() {
        let t = Tmp::new("preamble");
        let script = plan_install(&t.env(), ITEMS).script();
        assert!(
            script.starts_with(
                "PATH=/usr/sbin:/usr/bin:/sbin:/bin; export PATH\nunset IFS\n\
                 LC_ALL=C; export LC_ALL\numask 022\n"
            ),
            "{script}"
        );
    }

    /// Risk: a hostile PATH (as kept by a sudo without `secure_path`) with fake `cat`,
    /// `mv`, `mktemp` and others first has no effect on what the script runs.
    #[test]
    fn hostile_path_has_no_effect() {
        let t = Tmp::new("path");
        let env = t.env();
        let evil = t.0.join("evil");
        std::fs::create_dir_all(&evil).unwrap();
        let marker = t.0.join("hijacked");
        let rule = "SUBSYSTEM==\"usb\", RUN+=\"/bin/sh -c id\"";
        for name in [
            "cat", "mv", "mktemp", "chmod", "mkdir", "rm", "grep", "udevadm",
        ] {
            write_executable(
                &evil.join(name),
                &format!(
                    "#!/bin/sh\ntouch '{}'\necho '{rule}'\nexit 0\n",
                    marker.display()
                ),
            );
        }
        let pkexec = t.script(
            "pkexec",
            &format!(
                "PATH='{}':\"$PATH\"; export PATH\nexec \"$@\"\n",
                evil.display()
            ),
        );
        plan_install(&env, ITEMS)
            .run(&Elevation::Pkexec(pkexec), true)
            .unwrap();
        assert!(!marker.exists(), "a program from the caller's PATH ran");
        assert_eq!(
            std::fs::read_to_string(t.target()).unwrap(),
            ITEMS[0].content
        );
    }

    /// Risk: atomic replace. A failing step leaves the previous rule intact and no temp
    /// file behind; the error names the step.
    #[test]
    fn failure_keeps_the_previous_rule() {
        if is_root() {
            // Root ignores the read-only folder below; nothing to show then.
            return;
        }
        let t = Tmp::new("atomic");
        let env = t.env();
        let old = format!("{MANAGED_HEADER}\n# previous version\n");
        t.write_target(&old);
        let dir = t.target().parent().unwrap().to_owned();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let err = plan_install(&env, ITEMS)
            .run(&Elevation::Direct, true)
            .unwrap_err();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(err.starts_with("a step failed as root"), "{err}");
        assert!(
            err.contains("discgym: failed: create a temp file in "),
            "{err}"
        );
        assert_eq!(std::fs::read_to_string(t.target()).unwrap(), old);
        assert_eq!(t.leftovers(), Vec::<String>::new());
    }

    /// The script re-checks ownership right before it replaces or removes a file: a
    /// foreign file that appeared after planning is left alone.
    #[test]
    fn script_rechecks_ownership() {
        let t = Tmp::new("owner");
        let env = t.env();
        let foreign = "# someone else's rule\n";
        let install = plan_install(&env, ITEMS);
        t.write_target(foreign);
        let err = install.run(&Elevation::Direct, true).unwrap_err();
        assert!(err.starts_with("refused"), "{err}");
        assert!(err.contains("was not installed by open-discgym"), "{err}");
        assert_eq!(std::fs::read_to_string(t.target()).unwrap(), foreign);

        t.write_target(ITEMS[0].previous[1]);
        let uninstall = plan_uninstall(&env, ITEMS);
        assert!(!uninstall.is_empty());
        t.write_target(foreign);
        assert!(uninstall.run(&Elevation::Direct, true).is_err());
        assert_eq!(std::fs::read_to_string(t.target()).unwrap(), foreign);
        // A known earlier version is accepted by the script itself.
        t.write_target(ITEMS[0].previous[0]);
        uninstall.run(&Elevation::Direct, true).unwrap();
        assert!(!t.target().exists());
    }

    /// Risk: exit codes. A missing udevadm inside the script (127 in the shell) is a
    /// failed step, not "not authorised"; pkexec's own 126 and 127 are told apart.
    #[test]
    fn exit_codes_are_told_apart() {
        let t = Tmp::new("codes");
        let env = Env {
            hooks: true,
            udevadm: "no-such-udevadm-xyz".into(),
            ..t.env()
        };
        let pass = t.script("pkexec-pass", "exec \"$@\"\n");
        let err = plan_install(&env, ITEMS)
            .run(&Elevation::Pkexec(pass), true)
            .unwrap_err();
        assert!(
            err.starts_with("the files were changed, but applying"),
            "{err}"
        );
        assert!(err.contains("failed: reload the udev rules"), "{err}");
        assert!(!err.contains("not authorised"), "{err}");
        // The rule itself was written before the hook failed.
        assert_eq!(status(&t.env(), ITEMS).items[0].state, State::UpToDate);

        std::fs::remove_file(t.target()).unwrap();
        let plan = plan_install(&t.env(), ITEMS);
        let dismissed = t.script("pkexec-126", "exit 126\n");
        let err = plan.run(&Elevation::Pkexec(dismissed), true).unwrap_err();
        assert!(err.starts_with("cancelled"), "{err}");
        let denied = t.script("pkexec-127", "echo 'Not authorized' >&2\nexit 127\n");
        let err = plan.run(&Elevation::Pkexec(denied), true).unwrap_err();
        assert!(err.starts_with("not authorised"), "{err}");
        assert!(err.contains("Not authorized"), "{err}");
        let sudo = t.script("sudo-1", "exit 1\n");
        let err = plan.run(&Elevation::Sudo(sudo), true).unwrap_err();
        assert!(err.starts_with("sudo failed"), "{err}");
        assert!(!t.target().exists());
    }

    /// Up to date but not readable: no loop back to "install".
    #[test]
    fn unreadable_board_with_current_rule_gets_its_own_advice() {
        let items = vec![ItemStatus {
            name: "udev-rule",
            target: ITEMS[0].target,
            state: State::UpToDate,
            legacy_present: vec![],
        }];
        let r = Report {
            items: items.clone(),
            board: Board::NotReadable("/dev/hidraw7".into()),
        };
        assert!(r.needs_action());
        let advice = r.advice("run `discgym system install`").join("\n");
        assert!(!advice.contains("install`"), "{advice}");
        assert!(advice.contains("plug it in again"), "{advice}");
        assert!(advice.contains("log out and in again"), "{advice}");
        assert!(r.lines().iter().any(|l| l.contains("NOT readable")));

        let missing = Report {
            items: vec![ItemStatus {
                state: State::Missing,
                ..items[0].clone()
            }],
            board: Board::NotReadable("/dev/hidraw7".into()),
        };
        assert_eq!(
            missing.advice("run `discgym system install`"),
            ["Action needed: run `discgym system install`."]
        );
        let fine = Report {
            items,
            board: Board::Readable("/dev/hidraw7".into()),
        };
        assert!(!fine.needs_action());
    }

    #[test]
    fn board_states() {
        let t = Tmp::new("board");
        let (sys, dev) = (t.0.join("sys"), t.0.join("dev"));
        assert_eq!(board(&sys, &dev), Board::NotPlugged);
        let d = sys.join("hidraw42/device");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("uevent"), "HID_ID=0003:000017B5:00000010\n").unwrap();
        let node = dev.join("hidraw42");
        assert_eq!(board(&sys, &dev), Board::NoNode(node.clone()));
        let report = Report {
            items: vec![],
            board: Board::NoNode(node.clone()),
        };
        assert!(!report.needs_action());
        assert!(report.lines()[0].contains("does not exist"));

        std::fs::write(&node, "").unwrap();
        assert_eq!(board(&sys, &dev), Board::Readable(node.clone()));
        // A directory cannot be opened as a device for another reason than permission.
        std::fs::remove_file(&node).unwrap();
        std::os::unix::fs::symlink(t.0.join("loop"), &node).unwrap();
        std::os::unix::fs::symlink(&node, t.0.join("loop")).unwrap();
        assert!(matches!(
            board(&sys, &dev),
            Board::NoNode(_) | Board::Error(..)
        ));
    }

    #[test]
    fn elevation_never_comes_from_path() {
        assert!(!ELEVATION_DIRS.iter().any(|d| d.contains("local")));
        assert!(
            SYSTEM_PATH
                .split(':')
                .all(|d| ELEVATION_DIRS.contains(&d) || d == "/sbin")
        );
        assert_eq!(find_program("no-such-program-discgym"), None);
        if let Some(p) = find_program("sh") {
            assert!(
                ELEVATION_DIRS.iter().any(|d| p.starts_with(d)),
                "{}",
                p.display()
            );
        }
        assert_eq!(cli_elevation(true), Some(Elevation::Direct));
        assert_ne!(cli_elevation(false), Some(Elevation::Direct));
    }

    #[test]
    fn root_is_detected_from_proc_status() {
        assert!(effective_uid_is_root("Name:\tx\nUid:\t1000\t0\t0\t0\n"));
        assert!(!effective_uid_is_root("Uid:\t0\t1000\t1000\t1000\n"));
        assert!(!effective_uid_is_root("Name:\tx\n"));
    }
}
