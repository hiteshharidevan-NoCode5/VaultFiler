pub mod vault;

use eframe::egui;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(not(target_os = "android"))]
use std::process::Command;
use zeroize::Zeroize;

#[cfg(target_os = "android")]
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

#[cfg(target_os = "android")]
static ANDROID_FONT_SCALE_BITS: AtomicU32 = AtomicU32::new(0x40280000);
#[cfg(target_os = "android")]
static ANDROID_TOP_INSET_PX: AtomicU32 = AtomicU32::new(110);
#[cfg(target_os = "android")]
static ANDROID_BOTTOM_INSET_PX: AtomicU32 = AtomicU32::new(64);
#[cfg(target_os = "android")]
static ANDROID_BACK_REQUESTED: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_hitesh_vaultfiler_VaultActivity_onNativeBack(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
) {
    ANDROID_BACK_REQUESTED.store(true, Ordering::SeqCst);
}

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

fn mime_type_for_path(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "epub" => "application/epub+zip",
        "mobi" => "application/x-mobipocket-ebook",
        "djvu" => "image/vnd.djvu",
        "apk" => "application/vnd.android.package-archive",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "mp4" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "txt" | "md" | "json" | "csv" | "xml" | "rs" | "log" | "html" | "htm" => "text/plain",
        "zip" => "application/zip",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/vnd.rar",
        "tar" | "gz" => "application/x-tar",
        _ => "*/*",
    }
}

#[cfg(target_os = "android")]
fn call_android_bridge(method: &str, path: &Path, mime: &str) -> Result<(), String> {
    use jni::objects::{JObject, JValue};
    use jni::JavaVM;

    let ctx = ndk_context::android_context();
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let context_obj = unsafe { JObject::from_raw(ctx.context().cast()) };

    let class_loader = env
        .call_method(&context_obj, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])
        .map_err(|e| e.to_string())?
        .l()
        .map_err(|e| e.to_string())?;

    let cls_name = env
        .new_string("com.hitesh.vaultfiler.VaultBridge")
        .map_err(|e| e.to_string())?;
    let bridge_cls_obj = env
        .call_method(
            &class_loader,
            "loadClass",
            "(Ljava/lang/String;)Ljava/lang/Class;",
            &[JValue::Object(&cls_name)],
        )
        .map_err(|e| e.to_string())?
        .l()
        .map_err(|e| e.to_string())?;

    let bridge_cls: jni::objects::JClass = bridge_cls_obj.into();
    let j_path = env
        .new_string(path.to_string_lossy().as_ref())
        .map_err(|e| e.to_string())?;
    let j_mime = env.new_string(mime).map_err(|e| e.to_string())?;

    env.call_static_method(
        bridge_cls,
        method,
        "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)V",
        &[
            JValue::Object(&context_obj),
            JValue::Object(&j_path),
            JValue::Object(&j_mime),
        ],
    )
    .map_err(|e| {
        let _ = env.exception_clear();
        format!("Android intent error: {}", e)
    })?;

    Ok(())
}

#[cfg(target_os = "android")]
fn open_android_all_files_settings() -> Result<(), String> {
    use jni::objects::{JObject, JValue};
    use jni::JavaVM;

    let ctx = ndk_context::android_context();
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let context_obj = unsafe { JObject::from_raw(ctx.context().cast()) };

    let class_loader = env
        .call_method(&context_obj, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])
        .map_err(|e| e.to_string())?
        .l()
        .map_err(|e| e.to_string())?;

    let cls_name = env
        .new_string("com.hitesh.vaultfiler.VaultBridge")
        .map_err(|e| e.to_string())?;
    let bridge_cls_obj = env
        .call_method(
            &class_loader,
            "loadClass",
            "(Ljava/lang/String;)Ljava/lang/Class;",
            &[JValue::Object(&cls_name)],
        )
        .map_err(|e| e.to_string())?
        .l()
        .map_err(|e| e.to_string())?;

    let bridge_cls: jni::objects::JClass = bridge_cls_obj.into();
    env.call_static_method(
        bridge_cls,
        "openStorageSettings",
        "(Landroid/content/Context;)V",
        &[JValue::Object(&context_obj)],
    )
    .map_err(|e| {
        let _ = env.exception_clear();
        e.to_string()
    })?;
    Ok(())
}

fn open_externally(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let mime = mime_type_for_path(path);
        call_android_bridge("openFile", path, mime)
    }
    #[cfg(not(target_os = "android"))]
    {
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

fn share_externally(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let mime = mime_type_for_path(path);
        call_android_bridge("shareFile", path, mime)
    }
    #[cfg(not(target_os = "android"))]
    {
        open_externally(path)
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

fn badge_style(path: &Path, is_dir: bool, is_vlt: bool) -> (&'static str, egui::Color32) {
    if is_dir {
        return ("DIR", egui::Color32::from_rgb(235, 168, 52));
    }
    if is_vlt {
        return ("VLT", egui::Color32::from_rgb(45, 200, 180));
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "pdf" | "epub" | "mobi" | "djvu" => ("PDF", egui::Color32::from_rgb(225, 85, 85)),
        "apk" => ("APK", egui::Color32::from_rgb(72, 195, 115)),
        "zip" | "tar" | "gz" | "7z" | "rar" => ("ZIP", egui::Color32::from_rgb(168, 115, 235)),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" => ("IMG", egui::Color32::from_rgb(75, 165, 240)),
        "mp3" | "m4a" | "wav" | "ogg" | "flac" => ("AUD", egui::Color32::from_rgb(235, 120, 185)),
        "mp4" | "mkv" | "webm" | "mov" => ("VID", egui::Color32::from_rgb(240, 130, 65)),
        "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" => ("DOC", egui::Color32::from_rgb(95, 145, 235)),
        "txt" | "md" | "json" | "csv" | "xml" | "rs" | "html" => ("TXT", egui::Color32::from_rgb(140, 195, 210)),
        _ => ("FILE", egui::Color32::from_rgb(145, 155, 165)),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum SortMode {
    Name,
    Size,
    Type,
}

#[derive(Clone)]
enum ClipboardOp {
    Copy(PathBuf),
    Move(PathBuf),
}

pub struct VaultFilerApp {
    home_dir: PathBuf,
    current_dir: PathBuf,
    history: Vec<PathBuf>,
    entries: Vec<PathBuf>,
    search_query: String,
    sort_mode: SortMode,
    pin_input: String,
    unlocked_pin: Option<String>,
    show_hidden: bool,
    status_msg: String,
    preview_text: Option<(String, String)>,
    selected_item: Option<PathBuf>,
    clipboard: Option<ClipboardOp>,
    new_folder_modal: bool,
    new_folder_name: String,
    rename_target: Option<PathBuf>,
    rename_input: String,
    delete_target: Option<PathBuf>,
}

impl VaultFilerApp {
    pub fn new(start_dir: PathBuf) -> Self {
        let mut app = Self {
            home_dir: start_dir.clone(),
            current_dir: start_dir,
            history: Vec::new(),
            entries: Vec::new(),
            search_query: String::new(),
            sort_mode: SortMode::Name,
            pin_input: String::new(),
            unlocked_pin: None,
            show_hidden: false,
            status_msg: "Ready".into(),
            preview_text: None,
            selected_item: None,
            clipboard: None,
            new_folder_modal: false,
            new_folder_name: String::new(),
            rename_target: None,
            rename_input: String::new(),
            delete_target: None,
        };
        app.refresh();
        app
    }

    fn navigate_to(&mut self, target: PathBuf) {
        if target != self.current_dir {
            self.history.push(self.current_dir.clone());
            self.current_dir = target;
            self.selected_item = None;
            self.search_query.clear();
            self.refresh();
        }
    }

    fn go_back(&mut self) -> bool {
        if self.delete_target.is_some() {
            self.delete_target = None;
            return true;
        }
        if self.rename_target.is_some() {
            self.rename_target = None;
            return true;
        }
        if self.new_folder_modal {
            self.new_folder_modal = false;
            return true;
        }
        if self.selected_item.is_some() {
            self.selected_item = None;
            return true;
        }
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
        let query = self.search_query.trim().to_ascii_lowercase();
        if let Ok(read_dir) = fs::read_dir(&self.current_dir) {
            for entry in read_dir.flatten() {
                let path = entry.path();
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                let is_hidden = name.starts_with('.') || name.ends_with(".vlt");
                if is_hidden && !self.show_hidden {
                    continue;
                }
                if !query.is_empty() && !name.to_ascii_lowercase().contains(&query) {
                    continue;
                }
                self.entries.push(path);
            }
        }
        let mode = self.sort_mode;
        self.entries.sort_by(|a, b| {
            let a_dir = a.is_dir();
            let b_dir = b.is_dir();
            b_dir.cmp(&a_dir).then_with(|| match mode {
                SortMode::Name => a
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .cmp(
                        &b.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase(),
                    ),
                SortMode::Size => {
                    let sa = fs::metadata(a).map(|m| m.len()).unwrap_or(0);
                    let sb = fs::metadata(b).map(|m| m.len()).unwrap_or(0);
                    sb.cmp(&sa)
                }
                SortMode::Type => {
                    let ea = a.extension().and_then(|e| e.to_str()).unwrap_or("");
                    let eb = b.extension().and_then(|e| e.to_str()).unwrap_or("");
                    ea.cmp(eb).then_with(|| a.cmp(b))
                }
            })
        });
    }

    fn open_file_action(&mut self, path: &Path) {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
        if path.is_dir() {
            self.navigate_to(path.to_path_buf());
            return;
        }
        if name.ends_with(".vlt") {
            if let Some(ref pin) = self.unlocked_pin {
                match vault::decrypt_file_to_memory(path, pin) {
                    Ok(bytes) => {
                        let text = String::from_utf8_lossy(&bytes).into_owned();
                        self.preview_text = Some((name.to_string(), text));
                        self.status_msg = "Decrypted in RAM only".into();
                    }
                    Err(e) => self.status_msg = e,
                }
            } else {
                self.status_msg = "Enter PIN to unlock .vlt file".into();
            }
            return;
        }
        match open_externally(path) {
            Ok(_) => self.status_msg = format!("Opening {}...", name),
            Err(e) => self.status_msg = e,
        }
    }

    fn execute_paste(&mut self) {
        let Some(op) = self.clipboard.clone() else {
            return;
        };
        let (src, is_move) = match &op {
            ClipboardOp::Copy(p) => (p.clone(), false),
            ClipboardOp::Move(p) => (p.clone(), true),
        };
        let Some(file_name) = src.file_name() else {
            self.status_msg = "Invalid source path".into();
            return;
        };
        let mut dst = self.current_dir.join(file_name);
        if dst == src && !is_move {
            let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("copy");
            let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("");
            let new_name = if ext.is_empty() {
                format!("{}_copy", stem)
            } else {
                format!("{}_copy.{}", stem, ext)
            };
            dst = self.current_dir.join(new_name);
        }

        let res = if is_move {
            fs::rename(&src, &dst).or_else(|_| {
                if src.is_dir() {
                    copy_dir_recursive(&src, &dst)?;
                    fs::remove_dir_all(&src)
                } else {
                    fs::copy(&src, &dst)?;
                    fs::remove_file(&src)
                }
            })
        } else if src.is_dir() {
            copy_dir_recursive(&src, &dst)
        } else {
            fs::copy(&src, &dst).map(|_| ())
        };

        match res {
            Ok(_) => {
                if is_move {
                    self.clipboard = None;
                    self.status_msg = "Moved successfully".into();
                } else {
                    self.status_msg = "Copied successfully".into();
                }
                self.refresh();
            }
            Err(e) => self.status_msg = format!("Paste failed: {}", e),
        }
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
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }

        let mut style = (*ctx.style()).clone();
        style.text_styles.insert(
            egui::TextStyle::Body,
            egui::FontId::new(17.0, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            egui::FontId::new(16.0, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Monospace,
            egui::FontId::new(15.0, egui::FontFamily::Monospace),
        );
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(10.0, 7.0);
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
            ui.horizontal_wrapped(|ui| {
                let can_back = !self.history.is_empty() || self.current_dir != self.home_dir;
                if ui.add_enabled(can_back, egui::Button::new("⬅ Back")).clicked() {
                    self.go_back();
                }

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

                if ui.button("📁+ New").clicked() {
                    self.new_folder_name.clear();
                    self.new_folder_modal = true;
                }

                if self.clipboard.is_some() && ui.button("📋 Paste").clicked() {
                    self.execute_paste();
                }

                #[cfg(not(target_os = "android"))]
                if ui.button("➕ Win").clicked() {
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = Command::new(exe).arg(&self.current_dir).spawn();
                    }
                }
            });

            ui.horizontal_wrapped(|ui| {
                let search_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.search_query)
                        .desired_width(140.0)
                        .hint_text("🔍 Filter..."),
                );
                if search_resp.changed() {
                    self.refresh();
                }

                let sort_label = match self.sort_mode {
                    SortMode::Name => "Sort: Name",
                    SortMode::Size => "Sort: Size",
                    SortMode::Type => "Sort: Type",
                };
                if ui.button(sort_label).clicked() {
                    self.sort_mode = match self.sort_mode {
                        SortMode::Name => SortMode::Size,
                        SortMode::Size => SortMode::Type,
                        SortMode::Type => SortMode::Name,
                    };
                    self.refresh();
                }

                if self.unlocked_pin.is_none() {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.pin_input)
                            .password(true)
                            .desired_width(95.0)
                            .hint_text("PIN"),
                    );
                    if ui.button("🔓 Vault").clicked() && !self.pin_input.is_empty() {
                        self.unlocked_pin = Some(self.pin_input.clone());
                        self.pin_input.zeroize();
                        self.show_hidden = true;
                        self.status_msg = "Vault unlocked".into();
                        self.refresh();
                    }
                } else if ui.button("🔒 Lock").clicked() {
                    self.lock_vault();
                }
            });

            #[cfg(target_os = "android")]
            if self.entries.is_empty() && self.search_query.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(240, 180, 70),
                        "Empty or restricted:",
                    );
                    if ui.button("⚙ All Files Permission").clicked() {
                        let _ = open_android_all_files_settings();
                    }
                });
            }

            ui.label(
                egui::RichText::new(format!("📂 {}", self.current_dir.display()))
                    .size(14.0)
                    .color(egui::Color32::LIGHT_GRAY),
            );
            ui.add_space(2.0);
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            if let Some(sel) = self.selected_item.clone() {
                let sel_name = sel.file_name().and_then(|n| n.to_str()).unwrap_or("item");
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.strong(format!("Selected: {}", sel_name));
                    if ui.button("✖").clicked() {
                        self.selected_item = None;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    let open_lbl = if sel.extension().and_then(|e| e.to_str()) == Some("apk") {
                        "📦 Install"
                    } else if sel.is_dir() {
                        "📂 Open"
                    } else {
                        "↗ Open With"
                    };
                    if ui.button(open_lbl).clicked() {
                        self.open_file_action(&sel);
                        self.selected_item = None;
                    }
                    if !sel.is_dir() && ui.button("📤 Share").clicked() {
                        match share_externally(&sel) {
                            Ok(_) => self.status_msg = format!("Sharing {}...", sel_name),
                            Err(e) => self.status_msg = e,
                        }
                        self.selected_item = None;
                    }
                    if ui.button("📄 Copy").clicked() {
                        self.clipboard = Some(ClipboardOp::Copy(sel.clone()));
                        self.status_msg = format!("Copied '{}' — tap Paste in destination", sel_name);
                        self.selected_item = None;
                    }
                    if ui.button("✂ Move").clicked() {
                        self.clipboard = Some(ClipboardOp::Move(sel.clone()));
                        self.status_msg = format!("Ready to move '{}' — tap Paste in destination", sel_name);
                        self.selected_item = None;
                    }
                    if ui.button("✏ Rename").clicked() {
                        self.rename_input = sel_name.to_string();
                        self.rename_target = Some(sel.clone());
                        self.selected_item = None;
                    }
                    if ui
                        .button(egui::RichText::new("🗑 Delete").color(egui::Color32::from_rgb(245, 100, 100)))
                        .clicked()
                    {
                        self.delete_target = Some(sel.clone());
                        self.selected_item = None;
                    }
                });
                ui.separator();
            }

            ui.add_space(2.0);
            ui.label(&self.status_msg);
            ui.add_space(bottom_inset_pts);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let entries = self.entries.clone();
            egui::ScrollArea::vertical().show_rows(ui, 60.0, entries.len(), |ui, row_range| {
                for idx in row_range {
                    let path = &entries[idx];
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
                    let is_dir = path.is_dir();
                    let is_vlt = name.ends_with(".vlt");
                    let (badge_text, badge_color) = badge_style(path, is_dir, is_vlt);
                    let meta_line = if is_dir {
                        "Folder".to_string()
                    } else if let Ok(meta) = fs::metadata(path) {
                        format_size(meta.len())
                    } else {
                        "File".to_string()
                    };

                    ui.horizontal(|ui| {
                        egui::Frame::none()
                            .fill(badge_color)
                            .rounding(6.0)
                            .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(badge_text)
                                        .color(egui::Color32::BLACK)
                                        .strong()
                                        .size(13.0),
                                );
                            });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("⋮").clicked() {
                                self.selected_item = Some(path.clone());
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

                            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                                if ui
                                    .selectable_label(
                                        self.selected_item.as_ref() == Some(path),
                                        egui::RichText::new(name).strong().size(17.0),
                                    )
                                    .clicked()
                                {
                                    self.open_file_action(path);
                                }
                                ui.label(
                                    egui::RichText::new(meta_line)
                                        .color(egui::Color32::GRAY)
                                        .size(13.0),
                                );
                            });
                        });
                    });
                    ui.separator();
                }
            });
        });

        if self.new_folder_modal {
            egui::Window::new("Create New Folder")
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.text_edit_singleline(&mut self.new_folder_name);
                    ui.horizontal(|ui| {
                        if ui.button("Create").clicked() && !self.new_folder_name.trim().is_empty() {
                            let target = self.current_dir.join(self.new_folder_name.trim());
                            match fs::create_dir_all(&target) {
                                Ok(_) => {
                                    self.status_msg = format!("Created {}", self.new_folder_name.trim());
                                    self.new_folder_modal = false;
                                    self.refresh();
                                }
                                Err(e) => self.status_msg = format!("Error: {}", e),
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.new_folder_modal = false;
                        }
                    });
                });
        }

        if let Some(target) = self.rename_target.clone() {
            egui::Window::new("Rename Item")
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.text_edit_singleline(&mut self.rename_input);
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() && !self.rename_input.trim().is_empty() {
                            if let Some(parent) = target.parent() {
                                let new_path = parent.join(self.rename_input.trim());
                                match fs::rename(&target, &new_path) {
                                    Ok(_) => {
                                        self.status_msg = "Renamed successfully".into();
                                        self.rename_target = None;
                                        self.refresh();
                                    }
                                    Err(e) => self.status_msg = format!("Rename error: {}", e),
                                }
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.rename_target = None;
                        }
                    });
                });
        }

        if let Some(target) = self.delete_target.clone() {
            let t_name = target.file_name().and_then(|n| n.to_str()).unwrap_or("item");
            egui::Window::new("Confirm Delete")
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(format!("Permanently delete '{}'?", t_name));
                    ui.horizontal(|ui| {
                        if ui
                            .button(egui::RichText::new("Delete").color(egui::Color32::from_rgb(245, 90, 90)))
                            .clicked()
                        {
                            let res = if target.is_dir() {
                                fs::remove_dir_all(&target)
                            } else {
                                fs::remove_file(&target)
                            };
                            match res {
                                Ok(_) => {
                                    self.status_msg = format!("Deleted {}", t_name);
                                    self.delete_target = None;
                                    self.refresh();
                                }
                                Err(e) => self.status_msg = format!("Delete error: {}", e),
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.delete_target = None;
                        }
                    });
                });
        }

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
            builder.with_android_app(app_for_loop);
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
