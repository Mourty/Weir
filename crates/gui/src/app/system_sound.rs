//! The system's side of sound, as the window shows and changes it: the
//! system volume of Weir's own devices (the System pill on virtual strips
//! and buses, and the small window a click on it opens), which strip
//! everything else plays into and which bus applications listen to, and
//! the way to the desktop's own sound settings for the rest. All of it
//! belongs to the system: the desktop and its volume keys change it too.

use super::{App, Key};
use crate::{theme, widgets};
use egui::{RichText, Ui};
use weir_protocol::*;

/// Whether `target` is the system's default: the strip everything else
/// plays into, or the bus applications listen to.
pub(super) fn is_system_default(state: &FullState, target: StripOrBus) -> bool {
    let d = &state.system_defaults;
    match target {
        StripOrBus::Strip(id) => d.output.as_ref().and_then(|o| o.strip) == Some(id),
        StripOrBus::Bus(id) => d.input.as_ref().and_then(|i| i.bus) == Some(id),
    }
}

/// The system volume of a virtual strip's or bus's device, once the
/// system has said.
fn system_volume(state: &FullState, target: StripOrBus) -> Option<SystemVolume> {
    match target {
        StripOrBus::Strip(id) => state.system_volumes.strips.get(&id),
        StripOrBus::Bus(id) => state.system_volumes.buses.get(&id),
    }
    .copied()
}

/// The request setting the system volume of `target`.
pub(super) fn volume_request(
    target: StripOrBus,
    percent: Option<f32>,
    mute: Option<Flag>,
) -> Request {
    let (strip, bus) = match target {
        StripOrBus::Strip(id) => (Some(id), None),
        StripOrBus::Bus(id) => (None, Some(id)),
    };
    Request::SetSystemVolume(SystemVolumeParams {
        strip,
        bus,
        percent,
        mute,
        ..Default::default()
    })
}

/// What the system volume does to the sound, for the pill's tooltip and
/// its window.
fn what_it_does(target: StripOrBus, name: &str, default: bool) -> String {
    match target {
        StripOrBus::Strip(_) if default => format!(
            "The volume your desktop and your volume keys show for {name}. It turns \
             everything playing into {name} down before the strip's fader."
        ),
        StripOrBus::Strip(_) => format!(
            "The volume the desktop's sound settings show for {name}. It turns \
             everything playing into {name} down before the strip's fader."
        ),
        StripOrBus::Bus(_) => format!(
            "The volume the desktop's sound settings show for {name}. Whatever listens \
             to {name} hears it this much quieter than the bus's meter shows."
        ),
    }
}

impl App {
    /// The System pill, `width` wide, on a virtual strip or bus: always on
    /// the strip everything else plays into, since the volume keys move
    /// it, and elsewhere only while it turns something down, then in the
    /// warning color. A click opens a small window with more. `None` when
    /// it is not shown.
    pub(super) fn system_pill(
        &mut self,
        ui: &mut Ui,
        state: &FullState,
        target: StripOrBus,
        name: &str,
        width: f32,
    ) -> Option<egui::Response> {
        let v = system_volume(state, target)?;
        let everything_else =
            matches!(target, StripOrBus::Strip(_)) && is_system_default(state, target);
        if !everything_else && !v.is_reducing() {
            return None;
        }
        let key = Key::SystemVolume(target);
        let mut percent = self.value(key, v.percent());
        let label = if everything_else {
            "everything else"
        } else {
            "System"
        };
        let warn = !everything_else;
        let r = widgets::system_pill(ui, &mut percent, width, label, v.mute, warn);
        if r.changed() {
            self.set_value(key, percent);
        }
        let mut hover = what_it_does(target, name, everything_else);
        if everything_else {
            hover.push_str("\nApplications without a rule play here.");
        }
        hover.push_str("\nDrag or scroll to change it, double-click for 100%, click for more.");
        let r = r.on_hover_text(hover);
        egui::Popup::from_toggle_button_response(&r)
            .id(ui.make_persistent_id(("system_volume", target)))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(280.0)
            .show(|ui| self.system_volume_window(ui, target, name, v, everything_else));
        Some(r)
    }

    /// What a click on the System pill opens: what it is, a wide slider,
    /// mute and back to 100%.
    fn system_volume_window(
        &mut self,
        ui: &mut Ui,
        target: StripOrBus,
        name: &str,
        v: SystemVolume,
        everything_else: bool,
    ) {
        ui.label(RichText::new(format!("System volume · {name}")).strong());
        ui.label(
            RichText::new(what_it_does(target, name, everything_else))
                .size(12.0)
                .color(theme::p().text_dim),
        );
        ui.add_space(4.0);
        let key = Key::SystemVolume(target);
        let mut percent = self.value(key, v.percent());
        ui.spacing_mut().slider_width = 200.0;
        let r = ui.add(
            egui::Slider::new(&mut percent, 0.0..=100.0)
                .suffix("%")
                .fixed_decimals(0),
        );
        if r.changed() {
            self.set_value(key, percent);
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if ui.button(if v.mute { "Unmute" } else { "Mute" }).clicked() {
                self.actions
                    .push(volume_request(target, None, Some(Flag::Toggle)));
            }
            let full = !v.mute && v.percent() > 99.5;
            if ui
                .add_enabled(!full, egui::Button::new("Back to 100%"))
                .clicked()
            {
                self.actions
                    .push(volume_request(target, Some(100.0), Some(Flag::Set(false))));
            }
        });
    }

    /// The "…" menu's line making a virtual strip where everything else
    /// plays, or a virtual bus what applications listen to. Ticked, and
    /// not clickable, when it already is.
    pub(super) fn system_default_item(
        &mut self,
        ui: &mut Ui,
        state: &FullState,
        target: StripOrBus,
    ) {
        let mut is = is_system_default(state, target);
        let (label, what) = match target {
            StripOrBus::Strip(_) => (
                "Everything else plays here",
                "Applications without a rule play into this strip",
            ),
            StripOrBus::Bus(_) => (
                "Applications listen here",
                "Calls and recording applications listen to this bus, unless one is \
                 picked in their own settings",
            ),
        };
        let r = ui
            .add_enabled(!is, egui::Checkbox::new(&mut is, label))
            .on_hover_text(what)
            .on_disabled_hover_text(what);
        if r.clicked() {
            self.actions.push(match target {
                StripOrBus::Strip(id) => Request::SetDefaultOutput(DefaultOutputParams {
                    strip: Some(id),
                    device: None,
                }),
                StripOrBus::Bus(id) => Request::SetDefaultInput(DefaultInputParams {
                    bus: Some(id),
                    device: None,
                }),
            });
            ui.close();
        }
    }

    /// A list to pick where everything else plays: Weir's virtual strips,
    /// or a playback device past Weir.
    pub(super) fn default_output_picker(&mut self, ui: &mut Ui, state: &FullState, width: f32) {
        let now = state.system_defaults.output.as_ref();
        let strips: Vec<&Strip> = state
            .mixer
            .strips
            .iter()
            .filter(|s| s.kind == StripKind::Virtual)
            .collect();
        let devices: Vec<&DeviceInfo> = state
            .devices
            .iter()
            .filter(|d| d.kind == DeviceKind::Sink)
            .collect();
        let shown = match now {
            None => "nothing yet".to_string(),
            Some(d) => match d.strip.and_then(|id| state.mixer.strip(id)) {
                Some(s) => s.name.clone(),
                None => format!("{} (past Weir)", described(state, &d.device)),
            },
        };
        let mut picked = None;
        egui::ComboBox::from_id_salt("default_output")
            .selected_text(shown)
            .width(width)
            .truncate()
            .show_ui(ui, |ui| {
                ui.label(heading("Weir's strips"));
                for s in &strips {
                    let on = now.and_then(|d| d.strip) == Some(s.id);
                    if ui.selectable_label(on, &s.name).clicked() && !on {
                        picked = Some(DefaultOutputParams {
                            strip: Some(s.id),
                            device: None,
                        });
                    }
                }
                if !devices.is_empty() {
                    ui.separator();
                    ui.label(heading("Straight to a device, past Weir"));
                }
                for d in &devices {
                    let on = now.is_some_and(|n| n.device == d.name);
                    if ui
                        .selectable_label(on, &d.description)
                        .on_hover_text(&d.description)
                        .clicked()
                        && !on
                    {
                        picked = Some(DefaultOutputParams {
                            strip: None,
                            device: Some(d.name.clone()),
                        });
                    }
                }
            });
        if let Some(p) = picked {
            self.actions.push(Request::SetDefaultOutput(p));
        }
    }

    /// A list to pick what applications listen to: Weir's virtual buses,
    /// or a microphone past Weir.
    pub(super) fn default_input_picker(&mut self, ui: &mut Ui, state: &FullState, width: f32) {
        let now = state.system_defaults.input.as_ref();
        let buses: Vec<&Bus> = state
            .mixer
            .buses
            .iter()
            .filter(|b| b.kind == BusKind::Virtual)
            .collect();
        // Monitors are listed for hardware strips to record what a device
        // plays; the system's microphone is never one.
        let devices: Vec<&DeviceInfo> = state
            .devices
            .iter()
            .filter(|d| d.kind == DeviceKind::Source && !d.name.ends_with(".monitor"))
            .collect();
        let shown = match now {
            None => "nothing yet".to_string(),
            Some(d) => match d.bus.and_then(|id| state.mixer.bus(id)) {
                Some(b) => b.name.clone(),
                None => format!("{} (past Weir)", described(state, &d.device)),
            },
        };
        let mut picked = None;
        egui::ComboBox::from_id_salt("default_input")
            .selected_text(shown)
            .width(width)
            .truncate()
            .show_ui(ui, |ui| {
                ui.label(heading("Weir's buses"));
                for b in &buses {
                    let on = now.and_then(|d| d.bus) == Some(b.id);
                    if ui.selectable_label(on, &b.name).clicked() && !on {
                        picked = Some(DefaultInputParams {
                            bus: Some(b.id),
                            device: None,
                        });
                    }
                }
                if !devices.is_empty() {
                    ui.separator();
                    ui.label(heading("A microphone, past Weir"));
                }
                for d in &devices {
                    let on = now.is_some_and(|n| n.device == d.name);
                    if ui
                        .selectable_label(on, &d.description)
                        .on_hover_text(&d.description)
                        .clicked()
                        && !on
                    {
                        picked = Some(DefaultInputParams {
                            bus: None,
                            device: Some(d.name.clone()),
                        });
                    }
                }
            });
        if let Some(p) = picked {
            self.actions.push(Request::SetDefaultInput(p));
        }
    }

    /// Preferences › General: where applications play and listen when
    /// nothing else says, and the way to the desktop's sound settings.
    pub(super) fn system_sound_prefs(&mut self, ui: &mut Ui, state: &FullState) {
        let pick_w = 220.0;
        let rows: [(&str, &str); 2] = [
            (
                "Applications without a rule play into",
                "The system's default output. Your volume keys turn it up and down.",
            ),
            (
                "Applications listen to",
                "The system's default microphone. Calls and recording apps use it \
                 unless one is picked in their own settings.",
            ),
        ];
        for (k, (title, note)) in rows.into_iter().enumerate() {
            ui.horizontal_top(|ui| {
                let text_w = (ui.available_width() - pick_w - 18.0).max(160.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(text_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(text_w);
                        ui.label(title);
                        ui.label(RichText::new(note).size(12.0).color(theme::p().text_dim));
                    },
                );
                // Pinned to the right edge, so both lists line up whatever
                // their words.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if k == 0 {
                        self.default_output_picker(ui, state, pick_w);
                    } else {
                        self.default_input_picker(ui, state, pick_w);
                    }
                });
            });
            ui.add_space(8.0);
        }
        ui.separator();
        let place = if crate::hotkeys::on_kde() {
            "System Settings"
        } else {
            "your desktop's sound settings"
        };
        ui.horizontal_top(|ui| {
            let button_w = 170.0;
            let text_w = (ui.available_width() - button_w - 12.0).max(160.0);
            ui.allocate_ui_with_layout(
                egui::vec2(text_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(text_w);
                    ui.label(
                        RichText::new(format!(
                            "Everything else about your speakers, headphones and \
                             microphones is in {place}: which jack or Bluetooth headset, \
                             their names, and their own volumes."
                        ))
                        .size(12.0)
                        .color(theme::p().text_dim),
                    );
                },
            );
            if let Some(settings) = sound_settings() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if ui.button("Open Sound settings").clicked() {
                        settings.open();
                    }
                });
            }
        });
    }
}

/// A device by its description, or its name when the list lacks it.
fn described(state: &FullState, name: &str) -> String {
    state
        .devices
        .iter()
        .find(|d| d.name == name)
        .map_or_else(|| name.to_string(), |d| d.description.clone())
}

/// A small gray heading inside a list.
fn heading(text: &str) -> RichText {
    RichText::new(text).size(11.0).color(theme::p().text_dim)
}

/// The desktop's own sound settings: the program that shows them, and
/// what to give it.
pub(super) struct SoundSettings {
    program: &'static str,
    args: &'static [&'static str],
}

impl SoundSettings {
    /// Open them, without waiting; the window reaps the program when it
    /// ends.
    fn open(&self) {
        match std::process::Command::new(self.program)
            .args(self.args)
            .spawn()
        {
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            Err(e) => tracing::warn!("could not start {}: {e}", self.program),
        }
    }
}

/// Where this desktop keeps its sound settings, when the program for them
/// is installed: the desktop's own, else pavucontrol, which any desktop
/// can have.
pub(super) fn sound_settings() -> Option<SoundSettings> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let own: Option<SoundSettings> = desktop.split(':').find_map(|d| {
        let (program, args): (&'static str, &'static [&'static str]) = match d {
            "kde" => ("systemsettings", &["kcm_pulseaudio"]),
            "gnome" | "ubuntu" | "unity" => ("gnome-control-center", &["sound"]),
            "budgie" => ("budgie-control-center", &["sound"]),
            "x-cinnamon" | "cinnamon" => ("cinnamon-settings", &["sound"]),
            "cosmic" => ("cosmic-settings", &["sound"]),
            "mate" => ("mate-volume-control", &[]),
            _ => return None,
        };
        Some(SoundSettings { program, args })
    });
    own.into_iter()
        .chain(std::iter::once(SoundSettings {
            program: "pavucontrol",
            args: &[],
        }))
        .find(|s| on_path(s.program))
}

/// Whether `program` is installed where the shell would find it.
fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}
