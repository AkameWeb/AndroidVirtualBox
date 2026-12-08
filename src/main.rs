use eframe::egui;
use std::process::{Child, Command};
use std::path::{Path, PathBuf};
use serde::{Serialize, Deserialize};

// Описание одной виртуальной машины
#[derive(Serialize, Deserialize, Clone)]
struct VirtualMachine {
    id: usize,
    name: String,
    disk_path: String,
    iso_path: String, // Если пусто, загружаемся с диска
    ram_size: u32,
    cpu_cores: u32,
}

// База данных всех машин
#[derive(Serialize, Deserialize, Default)]
struct Database {
    next_id: usize,
    vms: Vec<VirtualMachine>,
}

struct AndroidManagerApp {
    db: Database,
    selected_vm_index: Option<usize>,
    qemu_process: Option<Child>,
    status_text: String,
    app_dir: PathBuf,
    found_qemu_dir: Option<PathBuf>,
}

impl AndroidManagerApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let app_dir = std::env::current_exe()
            .unwrap_or_default()
            .parent()
            .unwrap_or(Path::new("."))
            .to_path_buf();

        let db_path = app_dir.join("vms.json");

        let db: Database = if db_path.exists() {
            let content = std::fs::read_to_string(&db_path).unwrap_or_default();
            serde_json::from_str(&content).unwrap_or_default()
        } else {
            Database::default()
        };

        let found_qemu_dir = Self::find_qemu(&app_dir);

        let mut app = Self {
            db,
            selected_vm_index: None,
            qemu_process: None,
            status_text: "Готов к работе".to_owned(),
            app_dir,
            found_qemu_dir,
        };

        if app.found_qemu_dir.is_none() {
            app.status_text = "⚠ QEMU не найден рядом с программой!".to_owned();
        }

        app
    }

        fn find_qemu(app_dir: &Path) -> Option<PathBuf> {
        // 1. Ищем папку "qemu" рядом с программой
        let local_qemu = app_dir.join("qemu");
        if local_qemu.join("qemu-system-x86_64.exe").exists() {
            return Some(local_qemu);
        }
        // 2. Ищем exe прямо рядом с программой
        if app_dir.join("qemu-system-x86_64.exe").exists() {
            return Some(app_dir.to_path_buf());
        }
        // 3. Ищем в стандартной папке Windows (нужно для тестов при разработке)
        let standard_path = PathBuf::from(r"C:\Program Files\qemu");
        if standard_path.join("qemu-system-x86_64.exe").exists() {
            return Some(standard_path);
        }
        None
    }
    fn save_db(&self) {
        let db_path = self.app_dir.join("vms.json");
        if let Ok(json) = serde_json::to_string_pretty(&self.db) {
            let _ = std::fs::write(&db_path, json);
        }
    }

    // Создание новой VM
    fn create_new_vm(&mut self) {
        let new_id = self.db.next_id;
        self.db.next_id += 1;

        let new_vm = VirtualMachine {
            id: new_id,
            name: format!("Android VM {}", new_id),
            disk_path: "".to_owned(),
            iso_path: "".to_owned(),
            ram_size: 4096,
            cpu_cores: 4,
        };

        self.db.vms.push(new_vm);
        self.selected_vm_index = Some(self.db.vms.len() - 1);
        self.save_db();
    }

    fn start_vm(&mut self) {
        let qemu_dir = match &self.found_qemu_dir {
            Some(p) => p,
            None => {
                self.status_text = "Ошибка: QEMU не найден!".to_owned();
                return;
            }
        };

        let qemu_exe = qemu_dir.join("qemu-system-x86_64.exe");

        let vm = match self.selected_vm_index {
            Some(idx) => &self.db.vms[idx],
            None => return,
        };

        // Проверяем диск
        if vm.disk_path.is_empty() || !Path::new(&vm.disk_path).exists() {
            self.status_text = "Ошибка: Файл диска не выбран!".to_owned();
            return;
        }

        self.status_text = "Запуск...".to_owned();

        let mut cmd = Command::new(qemu_exe);
        cmd.args(&[
            "-accel", "whpx",
            "-m", &vm.ram_size.to_string(),
            "-smp", &vm.cpu_cores.to_string(),
            "-cpu", "host",
            "-machine", "q35",
            "-vga", "std",
            "-usb", "-device", "usb-tablet",
            "-netdev", "user,id=net0", 
            "-device", "e1000,netdev=net0",
            "-drive", &format!("file={},format=qcow2,if=virtio", vm.disk_path),
        ]);

        // Если указан ISO, подключаем его как CD-ROM и грузимся с него
        if !vm.iso_path.is_empty() && Path::new(&vm.iso_path).exists() {
            cmd.args(&["-cdrom", &vm.iso_path, "-boot", "d"]);
        }

        match cmd.spawn() {
            Ok(process) => {
                self.qemu_process = Some(process);
                self.status_text = "Работает ".to_owned();
            }
            Err(e) => {
                self.status_text = format!("Ошибка QEMU: {}", e);
            }
        }
    }

    fn stop_vm(&mut self) {
        if let Some(mut child) = self.qemu_process.take() {
            let _ = child.kill();
            self.status_text = "Остановлено ".to_owned();
        }
    }
}

impl eframe::App for AndroidManagerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Левая панель: Список ВМ
        egui::SidePanel::left("left_panel").resizable(true).show(ctx, |ui| {
            ui.heading("Мои машины");
            ui.separator();

            if ui.button("➕ Создать VM").clicked() {
                self.create_new_vm();
            }
            ui.separator();

            let mut delete_index = None;

            // Отрисовка списка
            for (i, vm) in self.db.vms.iter().enumerate() {
                let is_selected = self.selected_vm_index == Some(i);
                let label = if vm.iso_path.is_empty() {
                    format!("💻 {}", vm.name)
                } else {
                    format!("💿 {} (ISO)", vm.name)
                };

                if ui.selectable_label(is_selected, label).clicked() {
                    self.selected_vm_index = Some(i);
                }

                // Кнопка удаления
                if ui.small_button("❌").clicked() {
                    delete_index = Some(i);
                }
            }

            if let Some(idx) = delete_index {
                self.db.vms.remove(idx);
                self.selected_vm_index = None;
                self.save_db();
            }
        });

        // Центральная панель: Настройки выбранной ВМ
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Настройки виртуальной машины");
            ui.separator();

            // Проверка наличия QEMU
            let is_qemu_ready = if let Some(path) = &self.found_qemu_dir {
                ui.colored_label(egui::Color32::GREEN, format!(" QEMU: {}", path.display()));
                true
            } else {
                ui.colored_label(egui::Color32::RED, " QEMU не найден! Положите папку 'qemu' рядом с программой.");
                false
            };
            ui.separator();

            // Если машина выбрана
            if let Some(idx) = self.selected_vm_index {
                let vm = &mut self.db.vms[idx];
                let mut changed = false;

                ui.horizontal(|ui| {
                    ui.label("Имя:");
                    if ui.text_edit_singleline(&mut vm.name).changed() { changed = true; }
                });
                ui.separator();

                // Выбор файла диска
                ui.label("Жесткий диск (.qcow2):");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut vm.disk_path).desired_width(300.0));
                    
                    if ui.button("Обзор...").clicked() {
                        if let Some(path) = rfd::FileDialog::new().add_filter("QEMU Disk", &["qcow2"]).pick_file() {
                            vm.disk_path = path.display().to_string();
                            changed = true;
                        }
                    }

                    // Кнопка автоматического создания диска
                    if ui.button("➕ Создать").clicked() {
                        if let Some(qemu_dir) = &self.found_qemu_dir {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("QEMU Disk", &["qcow2"])
                                .set_file_name("android_disk.qcow2")
                                .save_file() 
                            {
                                let path_str = path.display().to_string();
                                let img_exe = qemu_dir.join("qemu-img.exe");
                                
                                // Вызываем qemu-img для создания пустого диска на 8 ГБ
                                let output = Command::new(img_exe)
                                    .args(&["create", "-f", "qcow2", &path_str, "8G"])
                                    .output();
                                
                                match output {
                                    Ok(_) => {
                                        vm.disk_path = path_str;
                                        changed = true;
                                        self.status_text = "Диск успешно создан!".to_owned();
                                    }
                                    Err(e) => {
                                        self.status_text = format!("Ошибка создания диска: {}", e);
                                    }
                                }
                            }
                        } else {
                            self.status_text = "Ошибка: QEMU не найден для создания диска.".to_owned();
                        }
                    }
                });

                // Выбор ISO
                ui.label("ISO образ (опционально, для установки):");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut vm.iso_path).desired_width(300.0));
                    if ui.button("Обзор...").clicked() {
                        if let Some(path) = rfd::FileDialog::new().add_filter("ISO Image", &["iso"]).pick_file() {
                            vm.iso_path = path.display().to_string();
                            changed = true;
                        }
                    }
                    // Кнопка очистки ISO (чтобы грузиться с диска)
                    if ui.button("🗑 Очистить").clicked() {
                        vm.iso_path = String::new();
                        changed = true;
                    }
                });

                ui.separator();

                // Ресурсы
                ui.label("Ресурсы:");
                if ui.add(egui::Slider::new(&mut vm.ram_size, 1024..=8192).text("RAM (MB)")).changed() { changed = true; }
                if ui.add(egui::Slider::new(&mut vm.cpu_cores, 1..=8).text("Ядра CPU")).changed() { changed = true; }

                if changed {
                    self.save_db();
                }

                ui.separator();
                ui.label(format!("Статус: {}", self.status_text));

                // Управление
                ui.horizontal(|ui| {
                    if self.qemu_process.is_none() {
                        // Блокируем кнопку запуска, если QEMU не найден
                        if ui.add_enabled(is_qemu_ready, egui::Button::new("▶ Запустить")).clicked() {
                            self.start_vm();
                        }
                    } else {
                        if ui.button("⏹ Остановить").clicked() {
                            self.stop_vm();
                        }
                    }
                });

            } else {
                ui.label("Выберите машину из списка слева или создайте новую.");
            }
        });

        // Проверка, не закрылось ли окно QEMU
        if let Some(child) = &mut self.qemu_process {
            if let Ok(Some(_)) = child.try_wait() {
                self.qemu_process = None;
                self.status_text = "Виртуальная машина выключена".to_owned();
            }
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([700.0, 500.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Android VM Manager",
        options,
        Box::new(|cc| Box::new(AndroidManagerApp::new(cc))),
    )
}