pub mod vault;

use eframe::egui;
use std::fs;
use std::path::PathBuf;
#[cfg(not(target_os = "android"))]
use std::process::Command;
use zeroize::Zeroize;

#[cfg(target_os = "android")]
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

#[cfg(target_os = "android")]
static ANDROID_FONT_SCALE_BITS: AtomicU32 = AtomicU32::new(0x40280000); // 2.625f32
#[cfg(target_os = "android")]
static ANDROID_TOP_INSET_PX: AtomicU32 = AtomicU32::new(110);
#[cfg(target_os = "android")]
static ANDROID_BOTTOM_INSET_PX: AtomicU32 = AtomicU32::new(64);
#[cfg(target_os = "android")]
static ANDROID_BACK_REQUESTED: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "android")]
fn update_android_metrics(app: &android_activity::AndroidApp) {
    let scale = app.config().density().map(|d| d as f32 / 160.0).unwrap_or(2.625);
    if scale > 0.1 {
        ANDROID_FONT_SCALE_BITS.store(scale.to_bits(), Ordering::Relaxed);
    }
    let rect = app.content_rect();
    let top = if rect.top > 0 { rect.top as u32 } else { (42.0 * scale) as u32 };
    let bottom = (24.0 * scale) as u32;
    ANDROID_TOP_INSET_PX.store(top, Ordering::Relaxed);
    ANDROID_BOTTOM_INSET_PX.store(bottom, Ordering::Relaxed);
}

#[cfg(target_os = "android")]
fn current_android_font_scale() -> f32 {
    f32::from_bits(ANDROID_FONT_SCALE_BITS.load(Ordering::Relaxed))
}

pub struct VaultFilerApp {
    home_dir: PathBuf,
    current_dir: PathBuf,
    history: Vec<PathBuf>,
    entries: Vec<PathBuf>,
    pin_input: String,
    unlocked_pin: Option<String>,
    show_hidden: bool,
    status_msg: String,
    preview_text: Option<(String, String)>,
}

impl VaultFilerApp {
    pub fn new(start_dir: PathBuf) -> Self {
        let mut app = Self {
            home_dir: start_dir.clone(),
            current_dir: start_dir,
            history: Vec::new(),
            entries: Vec::new(),
            pin_input: String::new(),
            unlocked_pin: None,
            show_hidden: false,
            status_msg: "Ready (Offline)".into(),
            preview_text: None,
        };
        app.refresh();
        app
    }

    fn navigate_to(&mut self, target: PathBuf) {
        if target != self.current_dir {
            self.history.push(self.current_dir.clone());
            self.current_dir = target;
            self.refresh();
        }
    }

    fn go_back(&mut self) -> bool {
        if self.preview_text.is_some() {
            self.preview_text = None;
            self.status_msg = "Closed preview".into();
            return true;
        }
        if let Some(prev) = self.history.pop() {
            self.current_dir = prev;
            self.refresh();
            self.status_msg = "Moved back".into();
            return true;
        }
        if self.current_dir != self.home_dir {
            if let Some(parent) = self.current_dir.parent() {
                self.current_dir = parent.to_path_buf();
                self.refresh();
                self.status_msg = "Moved to parent".into();
                return true;
            }
        }
        false
    }

    fn refresh(&mut self) {
        self.entries.clear();
        if let Ok(read_dir) = fs::read_dir(&self.current_dir) {
            for entry in read_dir.flatten() {
                let path = entry.path();
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                let is_hidden = name.starts_with('.') || name.ends_with(".vlt");
                if is_hidden && !self.show_hidden {
                    continue;
                }
                self.entries.push(path);
            }
        }
        self.entries.sort();
    }

    fn lock_vault(&mut self) {
        if let Some(mut pin) = self.unlocked_pin.take() {
            pin.zeroize();
        }
        self.pin_input.zeroize();
        self.show_hidden = false;
        self.preview_text = None;
        self.status_msg = "Vault locked & RAM wiped".into();
        self.refresh();
    }
}

impl Drop for VaultFilerApp {
    fn drop(&mut self) {
        self.lock_vault();
    }
}

impl eframe::App for VaultFilerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[allow(unused_mut)]
        let mut top_inset_pts = 6.0_f32;
        #[allow(unused_mut)]
        let mut bottom_inset_pts = 4.0_f32;

        #[cfg(target_os = "android")]
        {
            let sys_font_scale = current_android_font_scale();
            let target_ppp = (sys_font_scale * 1.25).clamp(1.5, 6.0);
            if (ctx.pixels_per_point() - target_ppp).abs() > 0.01 {
                ctx.set_pixels_per_point(target_ppp);
            }
            let top_px = ANDROID_TOP_INSET_PX.load(Ordering::Relaxed) as f32;
            let bottom_px = ANDROID_BOTTOM_INSET_PX.load(Ordering::Relaxed) as f32;
            top_inset_pts = (top_px / target_ppp).max(32.0);
            bottom_inset_pts = (bottom_px / target_ppp).max(16.0);
        }

        let mut style = (*ctx.style()).clone();
        style.text_styles.insert(
            egui::TextStyle::Body,
            egui::FontId::new(18.0, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            egui::FontId::new(17.0, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Monospace,
            egui::FontId::new(16.0, egui::FontFamily::Monospace),
        );
        style.spacing.item_spacing = egui::vec2(10.0, 10.0);
        style.spacing.button_padding = egui::vec2(12.0, 8.0);
        ctx.set_style(style);

        #[allow(unused_mut)]
        let mut system_back = ctx.input(|i| {
            i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Backspace)
        });
        #[cfg(target_os = "android")]
        if ANDROID_BACK_REQUESTED.swap(false, Ordering::SeqCst) {
            system_back = true;
        }
        let close_req = ctx.input(|i| i.viewport().close_requested());

        if system_back || close_req {
            if self.go_back() {
                if close_req {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                }
            } else if system_back && !close_req {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.add_space(top_inset_pts);
            ui.horizontal(|ui| {
                let can_up = self.current_dir.parent().is_some();
                if ui.add_enabled(can_up, egui::Button::new("⬆ Up")).clicked() {
                    if let Some(parent) = self.current_dir.parent() {
                        self.navigate_to(parent.to_path_buf());
                    }
                }

                let at_home = self.current_dir == self.home_dir;
                if ui.add_enabled(!at_home, egui::Button::new("🏠 Home")).clicked() {
                    let home = self.home_dir.clone();
                    self.navigate_to(home);
                    self.status_msg = "Returned Home".into();
                }

                if ui.button("🔄").clicked() {
                    self.refresh();
                    self.status_msg = "Refreshed".into();
                }

                #[cfg(not(target_os = "android"))]
                if ui.button("➕ Window").clicked() {
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = Command::new(exe).arg(&self.current_dir).spawn();
                    }
                }
            });

            ui.horizontal_wrapped(|ui| {
                if self.unlocked_pin.is_none() {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.pin_input)
                            .password(true)
                            .desired_width(120.0)
                            .hint_text("Enter PIN"),
                    );
                    if ui.button("🔓 Unlock Hidden").clicked() && !self.pin_input.is_empty() {
                        self.unlocked_pin = Some(self.pin_input.clone());
                        self.pin_input.zeroize();
                        self.show_hidden = true;
                        self.status_msg = "Hidden vault unlocked".into();
                        self.refresh();
                    }
                } else if ui.button("🔒 Lock Vault & Wipe RAM").clicked() {
                    self.lock_vault();
                }
            });

            ui.label(format!("📂 {}", self.current_dir.display()));
            ui.add_space(4.0);
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.label(&self.status_msg);
            ui.add_space(bottom_inset_pts);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let entries = self.entries.clone();
            egui::ScrollArea::vertical().show_rows(ui, 44.0, entries.len(), |ui, row_range| {
                for idx in row_range {
                    let path = &entries[idx];
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
                    let is_dir = path.is_dir();
                    let is_vlt = name.ends_with(".vlt");

                    ui.horizontal(|ui| {
                        let label = if is_dir {
                            format!("📁  {}", name)
                        } else if is_vlt {
                            format!("🔐  {}", name)
                        } else {
                            format!("📄  {}", name)
                        };

                        if ui.selectable_label(false, label).clicked() {
                            if is_dir {
                                self.navigate_to(path.clone());
                            } else if is_vlt {
                                if let Some(ref pin) = self.unlocked_pin {
                                    match vault::decrypt_file_to_memory(path, pin) {
                                        Ok(bytes) => {
                                            let text = String::from_utf8_lossy(&bytes).into_owned();
                                            self.preview_text = Some((name.to_string(), text));
                                            self.status_msg = "Decrypted in RAM only".into();
                                        }
                                        Err(e) => self.status_msg = e,
                                    }
                                }
                            }
                        }

                        if !is_dir && !is_vlt {
                            if let Some(ref pin) = self.unlocked_pin {
                                if ui.button("Hide").clicked() {
                                    let mut vlt_name = format!(".{}.vlt", name);
                                    let dst = self.current_dir.join(&vlt_name);
                                    vlt_name.zeroize();
                                    match vault::encrypt_file(path, &dst, pin) {
                                        Ok(_) => {
                                            let _ = fs::remove_file(path);
                                            self.status_msg = "Encrypted & hidden".into();
                                            self.refresh();
                                        }
                                        Err(e) => self.status_msg = e,
                                    }
                                }
                            }
                        }
                    });
                    ui.separator();
                }
            });
        });

        if let Some((title, content)) = self.preview_text.clone() {
            egui::Window::new(format!("RAM Preview: {}", title))
                .open(&mut true)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.monospace(&content);
                    });
                    if ui.button("Close & Wipe").clicked() {
                        self.preview_text = None;
                    }
                });
        }
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: android_activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    update_android_metrics(&app);
    let app_for_loop = app.clone();
    let app_for_events = app.clone();
    let start_dir = PathBuf::from("/storage/emulated/0");
    let options = eframe::NativeOptions {
        event_loop_builder: Some(Box::new(move |builder| {
            builder
                .with_android_app(app_for_loop)
                .with_android_back_button_handler(move || {
                    ANDROID_BACK_REQUESTED.store(true, Ordering::SeqCst);
                });
        })),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "VaultFiler",
        options,
        Box::new(move |_cc| {
            update_android_metrics(&app_for_events);
            Ok(Box::new(VaultFilerApp::new(start_dir)))
        }),
    );
}
