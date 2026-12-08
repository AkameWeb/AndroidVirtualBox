use eframe::egui;
use std::process::Command;
use std::path::{Path, PathBuf};
use std::fs;
use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize, Default)]
struct AppSettings {
    sdk_path: String,
}

#[derive(Default, Clone)]
struct AvdConfig {
    name: String,
    ram_size: u32,
    cpu_cores: u32,
    resolution: String,
}

struct SdkManagerApp {
    settings: AppSettings,
    app_dir: PathBuf,
    sdk_found: bool,
    avd_list: Vec<String>,
    status_text: String,
    
    // Создание новой VM
    available_versions: Vec<String>,
    selected_version: String,
    new_avd_name: String,

    // Настройки выбранной VM
    selected_avd: Option<String>,
    current_config: AvdConfig,
}

impl SdkManagerApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let app_dir = std::env::current_exe()
            .unwrap_or_default()
            .parent()
            .unwrap_or(Path::new("."))
            .to_path_buf();
            
        let config_path = app_dir.join("sdk_config.json");

        let settings = if config_path.exists() {
            let content = fs::read_to_string(&config_path).unwrap_or_default();
            serde_json::from_str(&content).unwrap_or_default()
        } else {
            let default_sdk = format!("{}\\AppData\\Local\\Android\\Sdk", std::env::var("USERPROFILE").unwrap_or_default());
            AppSettings { sdk_path: default_sdk }
        };

        let mut app = Self {
            settings,
            app_dir,
            sdk_found: false,
            avd_list: Vec::new(),
            status_text: "Готов к работе".to_owned(),
            available_versions: vec!["android-34".to_string(), "android-33".to_string(), "android-30".to_string()],
            selected_version: "android-34".to_string(),
            new_avd_name: "MyPhone".to_string(),
            selected_avd: None,
            current_config: AvdConfig::default(),
        };

        app.check_sdk();
        app.refresh_avd_list();
        app
    }

    fn save_settings(&self) {
        let config_path = self.app_dir.join("sdk_config.json");
        if let Ok(json) = serde_json::to_string_pretty(&self.settings) {
            let _ = fs::write(&config_path, json);
        }
    }

    fn check_sdk(&mut self) {
        let emulator_path = Path::new(&self.settings.sdk_path).join("emulator").join("emulator.exe");
        if emulator_path.exists() {
            self.sdk_found = true;
            self.status_text = "SDK найден! ✅".to_owned();
        } else {
            self.sdk_found = false;
            self.status_text = "SDK не найден! ❌".to_owned();
        }
    }

    fn refresh_avd_list(&mut self) {
        if !self.sdk_found { return; }
        let emulator_exe = Path::new(&self.settings.sdk_path).join("emulator").join("emulator.exe");
        
        if let Ok(out) = Command::new(emulator_exe).arg("-list-avds").output() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            self.avd_list = stdout.lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| l.trim().to_string())
                .collect();
        }
    }

    fn load_avd_config(&mut self, avd_name: &str) {
        let home = std::env::var("USERPROFILE").unwrap_or_default();
        let config_path = PathBuf::from(home).join(".android").join("avd").join(format!("{}.avd", avd_name)).join("config.ini");
        
        let mut ram = 2048;
        let mut cpu = 2;
        let mut res = "1080x1920".to_string();

        if config_path.exists() {
            let mut parser = configparser::ini::Ini::new();
            if parser.read(config_path.to_str().unwrap().to_string()).is_ok() {
                if let Some(val) = parser.get("hw", "hw.ramSize") { ram = val.parse().unwrap_or(2048); }
                if let Some(val) = parser.get("hw", "hw.cpu.ncore") { cpu = val.parse().unwrap_or(2); }
                let w = parser.get("hw", "hw.lcd.width").unwrap_or_else(|| "1080".to_string());
                let h = parser.get("hw", "hw.lcd.height").unwrap_or_else(|| "1920".to_string());
                res = format!("{}x{}", w, h);
            }
        }

        self.current_config = AvdConfig {
            name: avd_name.to_string(),
            ram_size: ram,
            cpu_cores: cpu,
            resolution: res,
        };
    }

    fn save_avd_config(&mut self) {
        let home = std::env::var("USERPROFILE").unwrap_or_default();
        let config_path = PathBuf::from(home).join(".android").join("avd").join(format!("{}.avd", self.current_config.name)).join("config.ini");

        if config_path.exists() {
            let mut parser = configparser::ini::Ini::new();
            let _ = parser.read(config_path.to_str().unwrap().to_string()); 
            
            parser.set("hw", "hw.ramSize", Some(self.current_config.ram_size.to_string()));
            parser.set("hw", "hw.cpu.ncore", Some(self.current_config.cpu_cores.to_string()));
            
            let parts: Vec<&str> = self.current_config.resolution.split('x').collect();
            if parts.len() == 2 {
                parser.set("hw", "hw.lcd.width", Some(parts[0].to_string()));
                parser.set("hw", "hw.lcd.height", Some(parts[1].to_string()));
            }

            if parser.write(config_path.to_str().unwrap().to_string()).is_ok() {
                self.status_text = "Настройки сохранены! ✅".to_owned();
            } else {
                self.status_text = "Ошибка сохранения config.ini".to_owned();
            }
        }
    }

    fn delete_avd(&mut self, avd_name: &str) {
        let avdmanager_path = Path::new(&self.settings.sdk_path).join("cmdline-tools").join("latest").join("bin").join("avdmanager.bat");
        
        let output = Command::new(avdmanager_path)
            .args(&["delete", "avd", "-n", avd_name])
            .output();

        if let Ok(out) = output {
            if out.status.success() {
                self.status_text = format!("AVD {} удален.", avd_name);
                self.selected_avd = None;
                self.refresh_avd_list();
            } else {
                self.status_text = format!("Ошибка удаления: {}", String::from_utf8_lossy(&out.stderr));
            }
        }
    }

    fn create_avd(&mut self) {
        let avdmanager_path = Path::new(&self.settings.sdk_path).join("cmdline-tools").join("latest").join("bin").join("avdmanager.bat");
        let image_path = format!("system-images;{};google_apis;x86_64", self.selected_version);

        let output = Command::new(avdmanager_path)
            .args(&["create", "avd", "-n", &self.new_avd_name, "-k", &image_path, "-d", "pixel_6", "--force"])
            .output();

        if let Ok(out) = output {
            if out.status.success() {
                self.status_text = "AVD успешно создан! ✅".to_owned();
                self.refresh_avd_list();
            } else {
                self.status_text = format!("Ошибка: {}", String::from_utf8_lossy(&out.stderr));
            }
        }
    }

    // ОБНОВЛЕННЫЙ ЗАПУСК: передаем RAM и CPU напрямую через флаги
    fn launch_avd(&self, avd_name: &str, ram: u32, cpu: u32) {
        let emulator_exe = Path::new(&self.settings.sdk_path).join("emulator").join("emulator.exe");
        
        let _ = Command::new(emulator_exe)
            .args(&[
                "-avd", avd_name, 
                "-no-snapshot-load",
                "-memory", &ram.to_string(),
                "-cores", &cpu.to_string()
            ]) 
            .spawn();
    }
}

impl eframe::App for SdkManagerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Левая панель: Список устройств
        egui::SidePanel::left("left_panel").resizable(true).default_width(200.0).show(ctx, |ui| {
            ui.heading("Мои устройства");
            ui.separator();
            
            if ui.button("🔄 Обновить").clicked() {
                self.refresh_avd_list();
            }

            let avd_list_clone = self.avd_list.clone();
            let mut clicked_avd: Option<String> = None;

            for avd in avd_list_clone {
                let is_selected = self.selected_avd.as_deref() == Some(&avd);
                if ui.selectable_label(is_selected, format!("📱 {}", avd)).clicked() {
                    clicked_avd = Some(avd.clone());
                }
            }

            if let Some(avd) = clicked_avd {
                self.selected_avd = Some(avd.clone());
                self.load_avd_config(&avd);
            }
        });

        // Центральная панель
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Android SDK Manager");
            ui.separator();

            ui.horizontal(|ui| {
                ui.label("Путь к SDK:");
                if ui.add(egui::TextEdit::singleline(&mut self.settings.sdk_path).desired_width(250.0)).changed() {
                    self.save_settings();
                }
                if ui.button("Проверить").clicked() {
                    self.check_sdk();
                    self.refresh_avd_list();
                }
            });
            
            ui.label(format!("Статус: {}", self.status_text));
            ui.separator();

            // Блок создания
            ui.group(|ui| {
                ui.heading("➕ Создать новую VM");
                ui.horizontal(|ui| {
                    ui.label("Имя:");
                    ui.add(egui::TextEdit::singleline(&mut self.new_avd_name).desired_width(100.0));
                    ui.label("Версия:");
                    egui::ComboBox::from_id_source("ver_combo").selected_text(&self.selected_version).show_ui(ui, |ui| {
                        for ver in &self.available_versions {
                            ui.selectable_value(&mut self.selected_version, ver.clone(), ver);
                        }
                    });
                    if ui.button("Создать").clicked() {
                        self.create_avd();
                    }
                });
            });

            // Блок настроек выбранной VM
            if let Some(avd_name) = self.selected_avd.clone() {
                ui.separator();
                ui.heading(format!("⚙ Настройки: {}", avd_name));
                
                ui.add(egui::Slider::new(&mut self.current_config.ram_size, 512..=8192).text("RAM (MB)"));
                ui.add(egui::Slider::new(&mut self.current_config.cpu_cores, 1..=8).text("Ядра CPU"));
                
                ui.horizontal(|ui| {
                    ui.label("Разрешение (напр. 1080x1920):");
                    ui.text_edit_singleline(&mut self.current_config.resolution);
                });

                let mut save_clicked = false;
                let mut launch_clicked = false;
                let mut delete_clicked = false;

                ui.horizontal(|ui| {
                    if ui.button("💾 Сохранить настройки").clicked() { save_clicked = true; }
                    if ui.button("▶ Запустить").clicked() { launch_clicked = true; }
                    if ui.button("❌ Удалить VM").clicked() { delete_clicked = true; }
                });

                if save_clicked { self.save_avd_config(); }
                if launch_clicked { 
                    // Передаем текущие значения в функцию запуска
                    self.launch_avd(&avd_name, self.current_config.ram_size, self.current_config.cpu_cores); 
                }
                if delete_clicked { self.delete_avd(&avd_name); }
            } else {
                ui.label("Выберите устройство слева для настройки.");
            }
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([700.0, 500.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Android SDK Manager",
        options,
        Box::new(|cc| Box::new(SdkManagerApp::new(cc))),
    )
}