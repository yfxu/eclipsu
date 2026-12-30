//! The page of the settings where the keys are changed. Changes are staged until they are
//! saved, which is not possible while two commands have the same keys.

use super::STAGED;
use crate::input::is_digit;
use crate::keymap::{COMMANDS, Keymap, SLOTS, Shortcut};
use egui::{Event, Key, RichText, Ui, vec2};

const SLOT: egui::Vec2 = vec2(112.0, 20.0);

#[derive(Default)]
pub struct Keybinds {
    /// `None` without changes.
    draft: Option<Keymap>,
    filter: String,
    /// The command and slot that wait for a key.
    waiting: Option<(usize, usize)>,
    /// A key that was just chosen. It does nothing else until it is released.
    held: Option<Key>,
    problem: Option<&'static str>,
}

impl Keybinds {
    pub fn is_staged(&self) -> bool {
        self.draft.is_some()
    }

    pub fn stop_waiting(&mut self) {
        self.waiting = None;
    }

    /// Takes the next keys if one is being chosen, so that they do nothing else. Call this
    /// before anything else looks at the keys.
    pub fn take_keys(&mut self, ctx: &egui::Context, saved: &Keymap) {
        if self.waiting.is_none() && self.held.is_none() {
            return;
        }
        let events = ctx.input_mut(|input| {
            let is_key = |e: &Event| {
                matches!(e, Event::Key { .. } | Event::Text(_) | Event::Copy | Event::Cut | Event::Paste(_))
            };
            let (keys, others) = std::mem::take(&mut input.events).into_iter().partition(is_key);
            input.events = others;
            let keys: Vec<Event> = keys;
            keys
        });
        for event in events {
            match event {
                Event::Key { key, pressed: false, .. } if self.held == Some(key) => self.held = None,
                Event::Key { key, physical_key, pressed: true, repeat: false, modifiers } => {
                    let Some(waiting) = self.waiting.filter(|_| !is_modifier(key)) else { continue };
                    self.held = Some(key);
                    self.waiting = None;
                    if key == Key::Escape {
                        continue;
                    }
                    // Shift+1 is "!" on many layouts.
                    let digit = physical_key.filter(|k| is_digit(*k) && modifiers.shift);
                    self.choose(waiting, Shortcut::new(modifiers, digit.unwrap_or(key)), saved);
                }
                // The system turns these keys into other events.
                Event::Copy | Event::Cut | Event::Paste(_) if self.waiting.take().is_some() => {
                    self.problem = Some("Ctrl+X, Ctrl+C and Ctrl+V cannot be changed.");
                }
                _ => {}
            }
        }
    }

    fn choose(&mut self, (command, slot): (usize, usize), shortcut: Shortcut, saved: &Keymap) {
        self.problem = shortcut.problem();
        if self.problem.is_none() {
            self.change(saved, |keys| keys.set(command, slot, Some(shortcut)));
        }
    }

    fn change(&mut self, saved: &Keymap, change: impl FnOnce(&mut Keymap)) {
        let mut keys = self.draft.take().unwrap_or_else(|| saved.clone());
        change(&mut keys);
        self.draft = Some(keys).filter(|k| k != saved);
    }

    /// Returns the keys to save.
    pub fn show(&mut self, ui: &mut Ui, saved: &Keymap, height: f32) -> Option<Keymap> {
        const BOTTOM: f32 = 58.0;
        let top = ui.cursor().top();
        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text("Search by name or key")
                .desired_width(f32::INFINITY),
        );
        let keys = self.draft.clone().unwrap_or_else(|| saved.clone());
        let list = height - (ui.cursor().top() - top) - BOTTOM;
        egui::ScrollArea::vertical()
            .max_height(list)
            .min_scrolled_height(list)
            .auto_shrink(false)
            .show(ui, |ui| self.list(ui, saved, &keys));
        ui.separator();
        self.bottom(ui, saved, &keys)
    }

    fn list(&mut self, ui: &mut Ui, saved: &Keymap, keys: &Keymap) {
        let filter = self.filter.trim().to_lowercase();
        let mut group = "";
        for (i, command) in COMMANDS.iter().enumerate() {
            let mut texts = keys.of(i).iter().map(|k| k.text().to_lowercase());
            let is_found = command.name.to_lowercase().contains(&filter)
                || command.group.to_lowercase().contains(&filter)
                || texts.any(|t| t.contains(&filter));
            if !is_found {
                continue;
            }
            if group != command.group {
                group = command.group;
                ui.add_space(4.0);
                ui.strong(group);
            }
            ui.horizontal(|ui| {
                let colour = if keys.of(i) == saved.of(i) {
                    ui.visuals().text_color()
                } else {
                    crate::layout::colours(ui.ctx()).legible(STAGED)
                };
                let width = ui.available_width() - SLOTS as f32 * (SLOT.x + ui.spacing().item_spacing.x);
                let name = egui::Label::new(RichText::new(command.name).color(colour)).truncate();
                ui.allocate_ui_with_layout(
                    vec2(width, SLOT.y),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(width);
                        ui.add(name);
                    },
                );
                for slot in 0..SLOTS {
                    self.slot(ui, saved, keys, i, slot);
                }
            });
        }
        if group.is_empty() {
            ui.weak("Nothing has this name or key.");
        }
    }

    fn slot(&mut self, ui: &mut Ui, saved: &Keymap, keys: &Keymap, command: usize, slot: usize) {
        let shortcut = keys.of(command).get(slot).copied();
        // The second one follows the first.
        if slot > keys.of(command).len() {
            ui.allocate_exact_size(SLOT, egui::Sense::hover());
            return;
        }
        let is_waiting = self.waiting == Some((command, slot));
        let conflict = shortcut.and_then(|s| keys.conflict(command, s));
        let text = match shortcut {
            _ if is_waiting => RichText::new("Press keys…").color(ui.visuals().strong_text_color()),
            Some(s) if conflict.is_some() => RichText::new(s.text()).color(ui.visuals().error_fg_color),
            Some(s) => RichText::new(s.text()),
            None if slot == 0 => RichText::new("None").weak(),
            None => RichText::new("+").weak(),
        };
        let button = egui::Button::selectable(is_waiting, text).frame_when_inactive(shortcut.is_some());
        let response = ui.add_sized(SLOT, button.truncate());
        let hint = match (conflict, shortcut) {
            (Some(other), _) => format!("Also used by “{}”", other.name),
            (None, Some(_)) => "Click to change, right click to remove".into(),
            (None, None) => "Click to add".into(),
        };
        let response = response.on_hover_text(hint);
        if response.clicked() {
            self.waiting = if is_waiting { None } else { Some((command, slot)) };
            self.problem = None;
        } else if response.secondary_clicked() && shortcut.is_some() {
            self.waiting = None;
            self.change(saved, |k| k.set(command, slot, None));
        }
    }

    fn bottom(&mut self, ui: &mut Ui, saved: &Keymap, keys: &Keymap) -> Option<Keymap> {
        let conflicts = keys.conflicts();
        let error = ui.visuals().error_fg_color;
        // Always there, so that the buttons do not move.
        let (text, colour) = match (self.waiting, self.problem, conflicts) {
            (Some(_), ..) => ("Press the new keys. Esc keeps the old ones.".into(), None),
            (_, Some(problem), _) => (problem.into(), Some(error)),
            (_, _, 1) => ("Two commands have the same keys (red).".into(), Some(error)),
            (_, _, n) if n > 1 => (format!("{n} keys belong to several commands (red)."), Some(error)),
            _ if self.is_staged() => (
                "These changes are not saved yet.".into(),
                Some(crate::layout::colours(ui.ctx()).legible(STAGED)),
            ),
            _ => ("Click keys to change them, right click to remove them.".into(), None),
        };
        ui.label(RichText::new(text).color(colour.unwrap_or(ui.visuals().weak_text_color())));
        let mut result = None;
        ui.horizontal(|ui| {
            let can_save = self.is_staged() && conflicts == 0;
            let save = ui.add_enabled(can_save, egui::Button::new("Save keys"));
            if save.on_disabled_hover_text("There is nothing to save, or keys are used twice").clicked() {
                result = self.draft.take();
            }
            if ui.add_enabled(self.is_staged(), egui::Button::new("Discard")).clicked() {
                (self.draft, self.waiting, self.problem) = (None, None, None);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let button = ui.button("Reset all to default");
                if button.on_hover_text("Takes effect with “Save keys”").clicked() {
                    (self.waiting, self.problem) = (None, None);
                    self.draft = Some(Keymap::default()).filter(|k| k != saved);
                }
            });
        });
        result
    }
}

fn is_modifier(key: Key) -> bool {
    use Key::*;
    matches!(
        key,
        ShiftLeft
            | ShiftRight
            | ControlLeft
            | ControlRight
            | AltLeft
            | AltRight
            | SuperLeft
            | SuperRight
            | CapsLock
            | NumLock
            | ScrollLock
    )
}
