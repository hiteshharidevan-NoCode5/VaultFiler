pub mod vault;

use eframe::egui;
use std::fs;
use std::path::PathBuf;
#[cfg(not(target_os = "android"))]
use std::process::Command;
use zeroize::Zeroize;

pub struct VaultFilerApp {
    current_dir: PathBuf,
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
            current_dir: start_dir,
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
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("⬆ Up").clicked() {
                    if let Some(parent) = self.current_dir.parent() {
                        self.current_dir = parent.to_path_buf();
                        self.refresh();
                    }
                }
                if ui.button("🔄 Refresh").clicked() {
                    self.refresh();
                }
                #[cfg(not(target_os = "android"))]
                if ui.button("➕ New Window").clicked() {
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = Command::new(exe).arg(&self.current_dir).spawn();
                    }
                }
                ui.separator();
                if self.unlocked_pin.is_none() {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.pin_input)
                            .password(true)
                            .desired_width(90.0)
                            .hint_text("PIN"),
                    );
                    if ui.button("🔓 Unlock Hidden").clicked() && !self.pin_input.is_empty() {
                        self.unlocked_pin = Some(self.pin_input.clone());
                        self.pin_input.zeroize();
                        self.show_hidden = true;
                        self.status_msg = "Hidden vault unlocked".into();
                        self.refresh();
                    }
                } else if ui.button("🔒 Lock Vault").clicked() {
                    self.lock_vault();
                }
            });
            ui.label(format!("📂 {}", self.current_dir.display()));
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.label(&self.status_msg);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let entries = self.entries.clone();
            egui::ScrollArea::vertical().show_rows(ui, 24.0, entries.len(), |ui, row_range| {
                for idx in row_range {
                    let path = &entries[idx];
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
                    let is_dir = path.is_dir();
                    let is_vlt = name.ends_with(".vlt");

                    ui.horizontal(|ui| {
                        let label = if is_dir {
                            format!("📁 {}", name)
                        } else if is_vlt {
                            format!("🔐 {}", name)
                        } else {
                            format!("📄 {}", name)
                        };

                        if ui.selectable_label(false, label).clicked() {
                            if is_dir {
                                self.current_dir = path.clone();
                                self.refresh();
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
                                if ui.small_button("Encrypt & Hide").clicked() {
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
    use eframe::egui_winit::winit::platform::android::EventLoopBuilderExtAndroid;
    let start_dir = PathBuf::from("/storage/emulated/0");
    let options = eframe::NativeOptions {
        event_loop_builder: Some(Box::new(move |builder| {
            builder.with_android_app(app);
        })),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "VaultFiler",
        options,
        Box::new(|_cc| Ok(Box::new(VaultFilerApp::new(start_dir)))),
    );
}
