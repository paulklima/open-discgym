// SPDX-License-Identifier: MIT OR Apache-2.0
//! The "System" section of the live view window: the same status, install and uninstall
//! as `discgym system` (shared logic in [`crate::system`]), elevated with `pkexec`.
//!
//! The window never runs as root. An action shows its exact commands first; after
//! confirming, a background thread stages the files and runs the whole plan as one
//! `pkexec /bin/sh -c <script>`, so the password dialog appears once and the Bevy main
//! thread never blocks.

use bevy::prelude::Resource;
use bevy_egui::egui;

/// Text in the window when the board exists but may not be read.
pub(crate) const PERMISSION_HINT: &str = "No permission to read the board.\n\
     Open \"System\" in the left panel and click \"Install / update\".";

pub(crate) use imp::{SystemPanel, confirm_window, section};

#[cfg(target_os = "linux")]
mod imp {
    use std::thread::JoinHandle;

    use super::{Resource, egui};
    use crate::system::{self, Env, ITEMS, Plan, Report};

    /// Elevation for the window (graphical password dialog).
    const PKEXEC: &str = "pkexec";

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

    /// State of the System section.
    #[derive(Resource, Default)]
    pub(crate) struct SystemPanel {
        report: Option<Report>,
        /// An action waiting for confirmation, with its plan.
        confirm: Option<(Action, Plan)>,
        running: Option<JoinHandle<Result<String, String>>>,
        /// Result of the last action, for people.
        result: Option<Result<String, String>>,
    }

    impl SystemPanel {
        fn refresh(&mut self) {
            self.report = Some(system::status(&Env::system(), ITEMS));
        }

        fn plan(action: Action) -> Plan {
            let env = Env::system();
            match action {
                Action::Install => system::plan_install(&env, ITEMS, &system::new_stage_dir()),
                Action::Uninstall => system::plan_uninstall(&env, ITEMS),
            }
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
        if panel.report.is_none() {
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
                            panel.confirm = Some((action, SystemPanel::plan(action)));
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

    /// The confirmation dialog of a pending action: shows the exact commands.
    pub(crate) fn confirm_window(ctx: &egui::Context, panel: &mut SystemPanel) {
        let Some((action, plan)) = &panel.confirm else {
            return;
        };
        let (action, mut close, mut run) = (*action, false, false);
        egui::Window::new(action.label())
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                if plan.is_empty() {
                    ui.label(match action {
                        Action::Install => "Everything is up to date; nothing to do.",
                        Action::Uninstall => "Nothing installed; nothing to do.",
                    });
                    close = ui.button("Close").clicked();
                    return;
                }
                for n in &plan.notes {
                    ui.label(n);
                }
                if system::in_path(PKEXEC) {
                    ui.label(
                        "These commands run as root with pkexec /bin/sh -c; \
                         your password is asked once:",
                    );
                    ui.add(egui::Label::new(egui::RichText::new(plan.script()).monospace()).wrap());
                    if action == Action::Uninstall {
                        ui.label(
                            "Access already granted to a plugged-in board may stay until it \
                             is re-plugged.",
                        );
                    }
                    ui.horizontal(|ui| {
                        run = ui.button("Run").clicked();
                        close = ui.button("Cancel").clicked();
                    });
                } else {
                    ui.label("pkexec was not found. Run this in a terminal instead:");
                    ui.monospace(action.cli());
                    close = ui.button("Close").clicked();
                }
            });
        if run && let Some((_, plan)) = panel.confirm.take() {
            panel.result = None;
            panel.running = Some(std::thread::spawn(move || {
                plan.run_as_one(&[PKEXEC.to_owned()])
            }));
        } else if close {
            panel.confirm = None;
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
}
