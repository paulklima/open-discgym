// SPDX-License-Identifier: MIT OR Apache-2.0
//! The "System" section of the live view window: the same status, install and uninstall
//! as `discgym system` (shared logic in [`crate::system`]), elevated with `pkexec`.
//!
//! The window never runs as root (it refuses to start as root). An action shows the exact
//! script first, including the file contents it writes; after confirming, a background
//! thread runs it as one `pkexec env -i /bin/sh -c <script>`, so the password dialog appears once
//! and the Bevy main thread never blocks. The status is checked again when the board
//! connects or disconnects, so it follows a re-plug without clicking "Check".

use bevy::prelude::Resource;
use bevy_egui::egui;

/// Text in the window when the board exists but may not be read.
pub(crate) const PERMISSION_HINT: &str = "No permission to read the board.\n\
     See \"System\" in the left panel for what to do.";

pub(crate) use imp::{SystemPanel, confirm_window, section};

#[cfg(target_os = "linux")]
mod imp {
    use std::thread::JoinHandle;

    use super::{Resource, egui};
    use crate::system::{self, Elevation, Env, ITEMS, Plan, Report};

    /// How the window asks to install.
    const INSTALL_HINT: &str = "click \"Install / update\"";

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Action {
        Install,
        Uninstall,
    }

    impl Action {
        fn label(self) -> &'static str {
            match self {
                Action::Install => "Install / update",
                Action::Uninstall => "Uninstall",
            }
        }
        fn cli(self) -> &'static str {
            match self {
                Action::Install => "discgym system install",
                Action::Uninstall => "discgym system uninstall",
            }
        }
    }

    /// An action waiting for confirmation.
    struct Confirm {
        action: Action,
        plan: Plan,
        /// pkexec, looked up once when the dialog opened; `None`: not installed.
        pkexec: Option<Elevation>,
        /// The system changed after the dialog opened; the plan shown is the new one.
        changed: bool,
    }

    /// The plan of `action` for the system as it is now.
    fn plan_now(action: Action) -> Plan {
        let env = Env::system();
        match action {
            Action::Install => system::plan_install(&env, ITEMS),
            Action::Uninstall => system::plan_uninstall(&env, ITEMS),
        }
    }

    /// Run was clicked on `shown`; `fresh` is the plan computed again just now. Runs only
    /// what was shown: if the system changed meanwhile, returns the new plan to show
    /// instead.
    fn confirm_run(shown: Plan, fresh: Plan) -> Result<Plan, Plan> {
        if shown == fresh {
            Ok(shown)
        } else {
            Err(fresh)
        }
    }

    /// State of the System section.
    #[derive(Resource, Default)]
    pub(crate) struct SystemPanel {
        report: Option<Report>,
        /// The status should be checked again (the board connected or disconnected).
        stale: bool,
        confirm: Option<Confirm>,
        running: Option<JoinHandle<Result<String, String>>>,
        /// Result of the last action, for people.
        result: Option<Result<String, String>>,
    }

    impl SystemPanel {
        fn refresh(&mut self) {
            self.report = Some(system::status(&Env::system(), ITEMS));
            self.stale = false;
        }

        /// Checks the status again on the next frame, e.g. after the board connected.
        pub(crate) fn mark_stale(&mut self) {
            self.stale = true;
        }

        /// Esc: closes the confirmation dialog, or is ignored while an action runs (the
        /// password dialog is open). Returns whether Esc was used here; if not, the
        /// window may quit.
        pub(crate) fn handle_escape(&mut self) -> bool {
            if self.running.is_some() {
                return true;
            }
            self.confirm.take().is_some()
        }

        fn open(&mut self, action: Action) {
            self.confirm = Some(Confirm {
                action,
                plan: plan_now(action),
                pkexec: Elevation::pkexec(),
                changed: false,
            });
        }

        /// Collects a finished action and refreshes the status.
        fn poll(&mut self) {
            if self.running.as_ref().is_some_and(JoinHandle::is_finished) {
                if let Some(h) = self.running.take() {
                    self.result = Some(
                        h.join()
                            .unwrap_or_else(|_| Err("the action thread panicked".into())),
                    );
                }
                self.refresh();
            }
        }
    }

    /// The System section in the side panel. `highlight`: the board is not readable.
    pub(crate) fn section(ui: &mut egui::Ui, panel: &mut SystemPanel, highlight: bool) {
        panel.poll();
        if panel.report.is_none() || panel.stale {
            panel.refresh();
        }
        let needs_action = panel.report.as_ref().is_some_and(Report::needs_action);
        egui::CollapsingHeader::new("System")
            .default_open(needs_action || highlight)
            .show(ui, |ui| {
                if let Some(report) = &panel.report {
                    for line in report.lines() {
                        ui.label(line);
                    }
                    for line in report.advice(INSTALL_HINT) {
                        ui.colored_label(egui::Color32::from_rgb(230, 180, 60), line);
                    }
                }
                if panel.running.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Running (password dialog) …");
                    });
                    return;
                }
                ui.horizontal(|ui| {
                    if ui.button("Check").clicked() {
                        panel.refresh();
                        panel.result = None;
                    }
                    for action in [Action::Install, Action::Uninstall] {
                        if ui.button(action.label()).clicked() {
                            panel.open(action);
                        }
                    }
                });
                match &panel.result {
                    Some(Ok(out)) => {
                        ui.colored_label(egui::Color32::from_rgb(80, 200, 120), "Done.");
                        if !out.trim().is_empty() {
                            ui.monospace(out.trim());
                        }
                    }
                    Some(Err(e)) => {
                        ui.colored_label(egui::Color32::from_rgb(230, 90, 80), e.trim());
                    }
                    None => {}
                }
            });
    }

    /// The confirmation dialog of a pending action: shows the exact script that runs as
    /// root, including the file contents. Esc closes it (see
    /// [`SystemPanel::handle_escape`]).
    pub(crate) fn confirm_window(ctx: &egui::Context, panel: &mut SystemPanel) {
        let Some(c) = &panel.confirm else {
            return;
        };
        let (mut close, mut run) = (false, false);
        egui::Window::new(c.action.label())
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                if !c.plan.refusals.is_empty() {
                    for r in &c.plan.refusals {
                        ui.colored_label(egui::Color32::from_rgb(230, 90, 80), r);
                    }
                    ui.label("Nothing was changed.");
                    close = ui.button("Close").clicked();
                    return;
                }
                if c.plan.is_empty() {
                    ui.label(match c.action {
                        Action::Install => "Everything is up to date; nothing to do.",
                        Action::Uninstall => "Nothing installed; nothing to do.",
                    });
                    if c.action == Action::Install
                        && let Some(report) = &panel.report
                    {
                        for line in report.advice(INSTALL_HINT) {
                            ui.label(line);
                        }
                    }
                    close = ui.button("Close").clicked();
                    return;
                }
                if c.changed {
                    ui.colored_label(
                        egui::Color32::from_rgb(230, 180, 60),
                        "The system changed since this dialog opened. Please check the new \
                         script below.",
                    );
                }
                for n in &c.plan.notes {
                    ui.label(n);
                }
                if let Some(pkexec) = &c.pkexec {
                    ui.label(format!(
                        "This script runs as root ({}); your password is asked once:",
                        pkexec.describe()
                    ));
                    egui::ScrollArea::vertical()
                        .max_height(360.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(egui::RichText::new(c.plan.script()).monospace())
                                    .wrap(),
                            );
                        });
                    if c.action == Action::Uninstall {
                        ui.label(
                            "Access already granted to a plugged-in board may stay until it \
                             is re-plugged.",
                        );
                    }
                    ui.horizontal(|ui| {
                        run = ui.button("Run").clicked();
                        close = ui.button("Cancel (Esc)").clicked();
                    });
                } else {
                    ui.label("pkexec was not found. Run this in a terminal instead:");
                    ui.monospace(c.action.cli());
                    close = ui.button("Close").clicked();
                }
            });
        if run
            && let Some(Confirm {
                action,
                plan,
                pkexec: Some(pkexec),
                ..
            }) = panel.confirm.take()
        {
            match confirm_run(plan, plan_now(action)) {
                Ok(plan) => {
                    panel.result = None;
                    // If the window closes meanwhile, pkexec and the script finish on
                    // their own; files are replaced atomically, nothing is half-written.
                    panel.running = Some(std::thread::spawn(move || plan.run(&pkexec, true)));
                }
                Err(fresh) => {
                    panel.confirm = Some(Confirm {
                        action,
                        plan: fresh,
                        pkexec: Some(pkexec),
                        changed: true,
                    });
                }
            }
        } else if close {
            panel.confirm = None;
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn escape_closes_the_dialog_first_and_waits_for_a_running_action() {
            let mut p = SystemPanel::default();
            assert!(!p.handle_escape(), "nothing open: Esc quits");
            p.confirm = Some(Confirm {
                action: Action::Install,
                plan: Plan::default(),
                pkexec: None,
                changed: false,
            });
            assert!(p.handle_escape(), "Esc closes the dialog");
            assert!(p.confirm.is_none());
            assert!(!p.handle_escape());
            let (tx, rx) = std::sync::mpsc::channel::<()>();
            p.running = Some(std::thread::spawn(move || {
                let _ = rx.recv();
                Ok(String::new())
            }));
            assert!(p.handle_escape(), "ignored while running");
            assert!(p.handle_escape());
            drop(tx);
            p.running.take().unwrap().join().unwrap().unwrap();
            assert!(!p.handle_escape());
        }

        #[test]
        fn run_only_what_was_shown() {
            let mut shown = Plan::default();
            shown.notes.push("a".into());
            assert_eq!(confirm_run(shown.clone(), shown.clone()), Ok(shown.clone()));
            let mut fresh = Plan::default();
            fresh.notes.push("b".into());
            assert_eq!(confirm_run(shown, fresh.clone()), Err(fresh));
        }

        #[test]
        fn mark_stale_requests_a_new_check() {
            let mut p = SystemPanel::default();
            assert!(!p.stale);
            p.mark_stale();
            assert!(p.stale);
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use super::{Resource, egui};

    /// Nothing to set up outside Linux.
    #[derive(Resource, Default)]
    pub(crate) struct SystemPanel;

    pub(crate) fn section(ui: &mut egui::Ui, _: &mut SystemPanel, _: bool) {
        egui::CollapsingHeader::new("System").show(ui, |ui| {
            ui.label("Nothing to set up: the board needs no driver on this system.");
        });
    }

    pub(crate) fn confirm_window(_: &egui::Context, _: &mut SystemPanel) {}

    // Same methods as the Linux panel, so callers need no cfg; `self` is unused here.
    #[allow(clippy::unused_self)]
    impl SystemPanel {
        /// Nothing to check again outside Linux.
        pub(crate) fn mark_stale(&mut self) {}

        /// No dialog outside Linux: Esc always quits.
        pub(crate) fn handle_escape(&mut self) -> bool {
            false
        }
    }
}
