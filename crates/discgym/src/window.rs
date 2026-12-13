// SPDX-License-Identifier: MIT OR Apache-2.0
//! The live view as a desktop window (Bevy + `bevy_egui`, drawn with the egui painter).
//!
//! The source thread delivers events over a channel; a system drains it with `try_recv`
//! once per frame, so the Bevy main thread never blocks on the board. The pure logic
//! (mapping, trace, rate, texts) lives in [`crate::view`] and [`crate::live_state`].

use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::mpsc::TryRecvError;

use bevy::prelude::*;
use bevy::winit::WinitSettings;
use bevy_egui::egui::{self, Align2, Color32, FontId, Pos2, Stroke};
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass};
use discgym_core::source::{SourceEvent, SourceHandle, is_permission_error};
use discgym_core::{Status, Tilt};

use crate::live_state::{End, LiveState};
use crate::system_ui::{self, PERMISSION_HINT, SystemPanel};
use crate::view::{
    EDGE_DEG, LEVEL_ZONE_DEG, RING_STEP_DEG, SAFETY_LINE, VIEW_RANGE_DEG, alpha_u8, at_edge,
    deg_to_px, shock_marker_visible, status_label, status_message, tilt_to_screen,
};

/// The running source. `Receiver` is not `Sync`, a Bevy resource must be; the mutex is
/// only ever reached through `ResMut` (`get_mut`), so it never actually locks.
#[derive(Resource)]
struct Source(Mutex<SourceHandle>);

#[derive(Resource, Default)]
struct Live(LiveState);

/// Environment variables through which winit finds a display on Linux.
const DISPLAY_VARS: [&str; 3] = ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY"];

/// Whether a display can be reached, given a lookup of environment variables. Only
/// meaningful on Linux (Windows always has one).
fn has_display(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    DISPLAY_VARS
        .iter()
        .any(|v| var(v).is_some_and(|x| !x.is_empty()))
}

/// Whether the window may open here: not as root (Linux), and with a display. Call it
/// before starting the source, so a refusal does not open the board first.
///
/// # Errors
/// A message for people.
pub(crate) fn check_can_open() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if crate::system::is_root() {
        return Err(crate::system::ROOT_REFUSED.into());
    }
    if cfg!(target_os = "linux") && !has_display(|v| std::env::var_os(v)) {
        // winit would panic; say what to do instead.
        return Err(
            "discgym: no display found (WAYLAND_DISPLAY / DISPLAY not set).\n\
                    The text view works without one: discgym live"
                .into(),
        );
    }
    Ok(())
}

/// Printed after a panic in the window, e.g. when `DISPLAY` is set but stale (SSH
/// without X forwarding), which only winit notices.
const PANIC_HINT: &str = "discgym: the window stopped with an error (see above). If no window \
     appeared: check that DISPLAY / WAYLAND_DISPLAY point to a running display; without one \
     (e.g. over SSH) use the text view: discgym live";

/// Opens the live view window for `source` and runs until the window is closed or Esc.
/// `replay`: the source plays a recording (shows the REPLAY banner). Call
/// [`check_can_open`] first.
pub(crate) fn run(source: SourceHandle, replay: bool) -> ExitCode {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default_hook(info);
        eprintln!("{PANIC_HINT}");
    }));
    let exit = App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "open-discgym".into(),
                resolution: (1000_u32, 700_u32).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        // The board is the input device: keep updating while the window has no focus.
        .insert_resource(WinitSettings::continuous())
        .insert_resource(Source(Mutex::new(source)))
        .insert_resource(Live(LiveState::new(replay)))
        .init_resource::<SystemPanel>()
        .add_systems(Startup, spawn_camera)
        .add_systems(Update, (poll_source, keys).chain())
        .add_systems(EguiPrimaryContextPass, draw)
        .run();
    match exit {
        AppExit::Success => ExitCode::SUCCESS,
        AppExit::Error(code) => ExitCode::from(code.get()),
    }
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

/// Drains the source channel without blocking and advances the clock. A connect or
/// disconnect makes the System section check its status again (e.g. readable after a
/// re-plug).
fn poll_source(
    mut source: ResMut<Source>,
    mut live: ResMut<Live>,
    mut system: ResMut<SystemPanel>,
) {
    let source = source
        .0
        .get_mut()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    loop {
        match source.events.try_recv() {
            Ok(event) => {
                if !matches!(event, SourceEvent::Report { .. }) {
                    system.mark_stale();
                }
                live.0.handle(event);
            }
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => {
                live.0.end();
                break;
            }
        }
    }
    live.0.tick(source.now_s());
}

/// R recalibrates. Esc closes the System confirmation dialog if it is open, is ignored
/// while a System action runs (password dialog), and quits otherwise.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy passes system parameters such as `Res` by value"
)]
fn keys(
    input: Res<ButtonInput<KeyCode>>,
    mut live: ResMut<Live>,
    mut system: ResMut<SystemPanel>,
    mut exit: MessageWriter<AppExit>,
) {
    if input.just_pressed(KeyCode::KeyR) {
        live.0.recalibrate();
    }
    if input.just_pressed(KeyCode::Escape) && !system.handle_escape() {
        exit.write(AppExit::Success);
    }
}

fn draw(
    mut contexts: EguiContexts,
    mut live: ResMut<Live>,
    mut system: ResMut<SystemPanel>,
) -> Result {
    let ctx = contexts.ctx_mut()?.clone();
    let mut root = egui::Ui::new(
        ctx.clone(),
        "discgym-root".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.content_rect()),
    );
    egui::Panel::left("panel")
        .resizable(false)
        .exact_size(270.0)
        .show(&mut root, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| side_panel(ui, &mut live.0, &mut system));
        });
    egui::CentralPanel::default().show(&mut root, |ui| target(ui, &live.0));
    system_ui::confirm_window(&ctx, &mut system);
    Ok(())
}

/// The board exists but this user may not read it.
fn no_permission(live: &LiveState) -> bool {
    live.disconnected
        .as_deref()
        .is_some_and(is_permission_error)
}

fn side_panel(ui: &mut egui::Ui, live: &mut LiveState, system: &mut SystemPanel) {
    ui.heading("open-discgym");
    ui.label("Live view");
    ui.separator();
    let status = live.status();
    egui::Grid::new("values").num_columns(2).show(ui, |ui| {
        ui.label("Source");
        ui.label(&live.source);
        ui.end_row();
        ui.label("Status");
        ui.colored_label(status_color(status), status_label(status));
        ui.end_row();
        let pair = |t: Option<Tilt>| {
            t.map_or_else(
                || "–".to_owned(),
                |t| format!("x {:+.2}°  y {:+.2}°", t.x_deg, t.y_deg),
            )
        };
        ui.label("deg");
        ui.monospace(pair(live.last.map(|f| f.deg)));
        ui.end_row();
        ui.label("smooth");
        ui.monospace(pair(live.last.map(|f| f.smooth)));
        ui.end_row();
        ui.label("Zero point");
        ui.monospace(pair(live.last.and_then(|f| f.zero)));
        ui.end_row();
        ui.label("Shocks");
        ui.monospace(live.shocks.to_string());
        ui.end_row();
        ui.label("Rate");
        ui.monospace(
            live.rate_hz()
                .map_or_else(|| "–".to_owned(), |r| format!("{r:.1} Hz")),
        );
        ui.end_row();
    });
    if no_permission(live) {
        ui.colored_label(
            Color32::from_rgb(230, 90, 80),
            "No permission to read the board: see \"System\" below.",
        );
    } else if let Some(why) = &live.disconnected {
        ui.label(format!("Disconnected: {why}"));
    }
    if live.ended == Some(End::Failed) {
        ui.colored_label(
            Color32::from_rgb(230, 90, 80),
            "The source stopped unexpectedly.",
        );
    } else if live.ended.is_some() {
        ui.label("The source has ended.");
    }
    if live.bad_reports > 0 {
        ui.label(format!("Bad reports skipped: {}", live.bad_reports));
    }
    if let Some(e) = &live.last_error {
        ui.label(format!("Last bad report: {e}"));
    }
    ui.separator();
    if ui
        .button("Recalibrate (R)")
        .on_hover_text("Forget the zero point; let the board lie still and level")
        .clicked()
    {
        live.recalibrate();
    }
    ui.label("Esc quits (or closes a dialog).");
    ui.separator();
    system_ui::section(ui, system, no_permission(live));
    ui.separator();
    ui.label(egui::RichText::new(SAFETY_LINE).strong());
}

fn status_color(s: Status) -> Color32 {
    match s {
        Status::Ok => Color32::from_rgb(80, 200, 120),
        Status::NotCalibrated | Status::NotLevel => Color32::from_rgb(230, 180, 60),
        Status::NoData => Color32::from_rgb(230, 90, 80),
    }
}

fn pos(p: [f32; 2]) -> Pos2 {
    Pos2::new(p[0], p[1])
}

/// The target: rings, level zone, edge ring, trace, dot, shock marker and status message.
fn target(ui: &mut egui::Ui, live: &LiveState) {
    let rect = ui.available_rect_before_wrap();
    let painter = ui.painter_at(rect);
    let center = rect.center();
    let radius = 0.45 * rect.width().min(rect.height());
    let status = live.status();
    let dot = live.last.map(|f| f.smooth);
    let ok = status == Status::Ok;

    draw_grid(&painter, center, radius, ok && dot.is_some_and(at_edge));
    draw_trace_and_dot(&painter, live, center, radius, dot, ok);

    // Shock: a brief red ring around the target and a label.
    if shock_marker_visible(live.last_shock_s, live.now_s()) {
        let red = Color32::from_rgb(230, 60, 60);
        painter.circle_stroke(center, radius + 8.0, Stroke::new(5.0, red));
        painter.text(
            rect.right_top() + egui::vec2(-12.0, 12.0),
            Align2::RIGHT_TOP,
            "Shock",
            FontId::proportional(22.0),
            red,
        );
    }

    // Replay: say clearly that the dot shows a recording, not the board.
    if live.replay {
        painter.text(
            rect.left_top() + egui::vec2(12.0, 12.0),
            Align2::LEFT_TOP,
            "REPLAY – shows a recording, not the board",
            FontId::proportional(22.0),
            Color32::from_rgb(120, 170, 255),
        );
    }

    let why = if no_permission(live) {
        Some(PERMISSION_HINT)
    } else {
        live.disconnected.as_deref()
    };
    if let Some(msg) = status_message(status, why) {
        let galley = painter.layout(
            msg,
            FontId::proportional(24.0),
            status_color(status),
            radius * 1.8,
        );
        let at = center - galley.size() / 2.0;
        let bg = egui::Rect::from_min_size(at, galley.size()).expand(12.0);
        painter.rect_filled(bg, 8.0, Color32::from_black_alpha(200));
        painter.galley(at, galley, Color32::WHITE);
    }
}

/// Rings every [`RING_STEP_DEG`], cross hair, direction labels, level zone and edge ring.
fn draw_grid(painter: &egui::Painter, c: Pos2, radius: f32, edge_hit: bool) {
    let grid = Color32::from_gray(90);
    let mut ring = RING_STEP_DEG;
    while ring <= VIEW_RANGE_DEG + 1e-9 {
        let r = deg_to_px(ring, radius);
        painter.circle_stroke(c, r, Stroke::new(1.0, grid));
        painter.text(
            c + egui::vec2(r + 3.0, -3.0),
            Align2::LEFT_BOTTOM,
            format!("{ring:.0}°"),
            FontId::proportional(11.0),
            grid,
        );
        ring += RING_STEP_DEG;
    }
    for d in [egui::vec2(radius, 0.0), egui::vec2(0.0, radius)] {
        painter.line_segment([c - d, c + d], Stroke::new(1.0, grid));
    }
    let labels = [
        (
            egui::vec2(0.0, -radius - 4.0),
            Align2::CENTER_BOTTOM,
            "front",
        ),
        (egui::vec2(0.0, radius + 4.0), Align2::CENTER_TOP, "back"),
        (egui::vec2(-radius - 6.0, 0.0), Align2::RIGHT_CENTER, "left"),
        (egui::vec2(radius + 6.0, 0.0), Align2::LEFT_CENTER, "right"),
    ];
    for (offset, align, text) in labels {
        painter.text(
            c + offset,
            align,
            text,
            FontId::proportional(13.0),
            Color32::from_gray(150),
        );
    }
    painter.circle_filled(
        c,
        deg_to_px(LEVEL_ZONE_DEG, radius),
        Color32::from_rgba_unmultiplied(80, 200, 120, 40),
    );
    // The edge ring (mechanical stop) lights up while the dot is at the stop.
    let edge = if edge_hit {
        Stroke::new(4.0, Color32::from_rgb(240, 140, 40))
    } else {
        Stroke::new(2.0, Color32::from_rgb(160, 100, 50))
    };
    painter.circle_stroke(c, deg_to_px(EDGE_DEG, radius), edge);
}

/// The trace (fading over the last two seconds) and the dot, greyed whenever the status
/// is not ok (it then holds its last position).
fn draw_trace_and_dot(
    painter: &egui::Painter,
    live: &LiveState,
    c: Pos2,
    radius: f32,
    dot: Option<Tilt>,
    ok: bool,
) {
    let center = [c.x, c.y];
    let points: Vec<(Pos2, f32)> = live
        .trace()
        .map(|(t, a)| (pos(tilt_to_screen(t, center, radius)), a))
        .collect();
    for w in points.windows(2) {
        let color = Color32::from_rgba_unmultiplied(90, 160, 255, alpha_u8(w[1].1, 200));
        painter.line_segment([w[0].0, w[1].0], Stroke::new(2.0, color));
    }
    if let Some(t) = dot {
        let p = pos(tilt_to_screen(t, center, radius));
        let color = if ok {
            Color32::from_rgb(90, 160, 255)
        } else {
            Color32::from_gray(120)
        };
        painter.circle_filled(p, 10.0, color);
        painter.circle_stroke(p, 10.0, Stroke::new(1.5, Color32::WHITE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn display_detection() {
        assert!(!has_display(|_| None));
        assert!(!has_display(|_| Some(OsString::new())));
        assert!(has_display(|v| (v == "DISPLAY").then(|| ":0".into())));
        assert!(has_display(
            |v| (v == "WAYLAND_DISPLAY").then(|| "wayland-0".into())
        ));
    }
}
