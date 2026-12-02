use std::cmp::Reverse;
use std::collections::HashMap;

use egui::{Color32, RichText};

use crate::app::{bold, App, Dialog, FetchTarget, Screen, Step, OK_GREEN, WARN_RED};
use crate::storage::{CourseFile, CourseSort};
use crate::ui::{card, hint, primary_button, secondary_button};

/// How many warning messages a course card lists before "… ve N uyarı daha".
const WARNINGS_SHOWN: usize = 3;

fn sort_label(s: CourseSort) -> &'static str {
    match s {
        CourseSort::Recent => "Son değişiklik (yeni → eski)",
        CourseSort::Name => "Ders adı (A → Z)",
        CourseSort::Term => "Dönem (yeni → eski)",
        CourseSort::Warnings => "Uyarı sayısı (çok → az)",
    }
}

/// Sort key that follows the Turkish alphabet (ç after c, ı before i, …)
/// and ignores case.
fn tr_key(s: &str) -> Vec<u32> {
    const ALPHABET: &str = "abcçdefgğhıijklmnoöpqrsştuüvwxyz";
    s.trim()
        .chars()
        .flat_map(|c| match c {
            'I' => vec!['ı'],
            'İ' => vec!['i'],
            'â' | 'Â' => vec!['a'],
            'î' | 'Î' => vec!['i'],
            'û' | 'Û' => vec!['u'],
            _ => c.to_lowercase().collect(),
        })
        .map(|c| match ALPHABET.chars().position(|a| a == c) {
            Some(i) => 0x100 + i as u32,
            None if c.is_ascii() => c as u32,
            None => 0x1000 + c as u32,
        })
        .collect()
}

/// The course list in display order. `courses` arrives newest first and the
/// sorts are stable, so ties keep that order.
fn sorted<'a>(courses: &'a [CourseFile], warnings: &HashMap<String, Vec<String>>, sort: CourseSort) -> Vec<&'a CourseFile> {
    let mut v: Vec<&CourseFile> = courses.iter().collect();
    let name = |cf: &CourseFile| (cf.course.code_and_name.trim().is_empty(), tr_key(&cf.course.code_and_name));
    let term = |cf: &CourseFile| Reverse(tr_key(&cf.course.term));
    match sort {
        CourseSort::Recent => {}
        CourseSort::Name => v.sort_by_cached_key(|cf| (name(cf), term(cf))),
        CourseSort::Term => v.sort_by_cached_key(|cf| (term(cf), name(cf))),
        CourseSort::Warnings => v.sort_by_cached_key(|cf| Reverse(warnings.get(&cf.id).map_or(0, Vec::len))),
    }
    v
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    egui::Panel::top("home-top").show(ui, |ui| {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.heading("FEDEK Ders Değerlendirme");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                zoom_buttons(app, ui);
                if secondary_button(ui, "Program Çıktıları (PÇ)").clicked() {
                    app.screen = Screen::Programs;
                }
            });
        });
        ui.add_space(6.0);
    });

    egui::CentralPanel::default().show(ui, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(8.0);
            hint(ui, "Bir dersin dönem sonu ÖÇ-PÇ değerlendirmesini hazırlamak için yeni ders açın veya eski Excel dosyanızı içe aktarın. Yaptığınız her değişiklik kendiliğinden kaydedilir.");
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, "＋  Yeni Ders").clicked() {
                    if app.programs.len() == 1 {
                        let p = app.programs[0].clone();
                        app.new_course(p);
                    } else {
                        app.dialog = Some(Dialog::ChooseProgram);
                    }
                }
                if secondary_button(ui, "Bologna Bağlantısından Yeni Ders")
                    .on_hover_text("Bilgi paketindeki ders sayfasının bağlantısını yapıştırın; ders adı, ÖÇ'ler, PÇ'ler ve ilişki matrisi otomatik alınır.")
                    .clicked()
                {
                    app.dialog = Some(Dialog::BolognaUrl { text: String::new(), target: FetchTarget::NewCourse });
                }
                if secondary_button(ui, "Excel Dosyası İçe Aktar").clicked() {
                    app.import_excel();
                }
            });
            if let Some((msg, is_err)) = app.status_text() {
                let color = if is_err { WARN_RED } else { Color32::DARK_GREEN };
                ui.label(RichText::new(msg).color(color).size(14.0));
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.label(bold("Dersleriniz").size(19.0));
                if !app.courses.is_empty() {
                    let with_warnings = app.courses.iter().filter(|cf| app.course_warnings.get(&cf.id).is_some_and(|w| !w.is_empty())).count();
                    let total: usize = app.courses.iter().filter_map(|cf| app.course_warnings.get(&cf.id)).map(Vec::len).sum();
                    ui.add_space(8.0);
                    if total == 0 {
                        ui.label(RichText::new(format!("{} ders  ·  ✔ hiçbirinde uyarı yok", app.courses.len())).color(OK_GREEN).size(14.0));
                    } else {
                        ui.label(RichText::new(format!("{} ders  ·  ⚠ {with_warnings} derste toplam {total} uyarı", app.courses.len())).color(WARN_RED).size(14.0));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let before = app.settings.course_sort;
                        egui::ComboBox::from_id_salt("course-sort").selected_text(sort_label(before)).width(240.0).show_ui(ui, |ui| {
                            for s in CourseSort::ALL {
                                ui.selectable_value(&mut app.settings.course_sort, s, sort_label(s));
                            }
                        });
                        ui.label(RichText::new("Sırala:").size(14.0));
                        if app.settings.course_sort != before {
                            let _ = app.storage.save_settings(&app.settings);
                        }
                    });
                }
            });
            ui.add_space(4.0);

            if app.courses.is_empty() {
                ui.label(RichText::new("Henüz kayıtlı ders yok.").color(Color32::GRAY));
            }
            let mut action: Option<(String, &'static str)> = None;
            for cf in sorted(&app.courses, &app.course_warnings, app.settings.course_sort) {
                let c = &cf.course;
                let warnings = app.course_warnings.get(&cf.id).map_or(&[][..], Vec::as_slice);
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            let title = if c.code_and_name.trim().is_empty() { "(adsız ders)".to_string() } else { c.code_and_name.clone() };
                            ui.label(bold(title).size(18.0));
                            let mut meta = Vec::new();
                            if !c.term.is_empty() { meta.push(c.term.clone()); }
                            if !c.instructor.is_empty() { meta.push(c.instructor.clone()); }
                            meta.push(format!("{} değerlendirme", c.assessments.len()));
                            meta.push(format!("son değişiklik {}", cf.updated_at));
                            ui.label(RichText::new(meta.join("  ·  ")).color(Color32::DARK_GRAY).size(14.0));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(RichText::new("Sil").color(WARN_RED)).clicked() {
                                action = Some((cf.id.clone(), "delete"));
                            }
                            if ui.button("Yeni Döneme Kopyala").on_hover_text("Aynı ÖÇ ve PÇ eşleştirmesiyle, öğrenci ve puanları boş yeni bir dönem dosyası açar.").clicked() {
                                action = Some((cf.id.clone(), "copy"));
                            }
                            if primary_button(ui, "Aç").clicked() {
                                action = Some((cf.id.clone(), "open"));
                            }
                        });
                    });
                    ui.add_space(4.0);
                    if warnings.is_empty() {
                        ui.label(RichText::new("✔ Veride sorun görünmüyor").color(OK_GREEN).size(14.0));
                    } else {
                        ui.horizontal(|ui| {
                            ui.label(bold(format!("⚠ {} uyarı", warnings.len())).color(WARN_RED).size(15.0))
                                .on_hover_text(warnings.join("\n"));
                            if ui.link("Kontrolleri aç").on_hover_text("Dersi Sonuçlar ve Rapor adımında açar; tüm uyarılar orada listelenir.").clicked() {
                                action = Some((cf.id.clone(), "results"));
                            }
                        });
                        for w in warnings.iter().take(WARNINGS_SHOWN) {
                            ui.add(egui::Label::new(RichText::new(format!("•  {w}")).color(WARN_RED).size(14.0)).wrap());
                        }
                        if warnings.len() > WARNINGS_SHOWN {
                            ui.label(RichText::new(format!("… ve {} uyarı daha", warnings.len() - WARNINGS_SHOWN)).color(Color32::DARK_GRAY).size(14.0))
                                .on_hover_text(warnings[WARNINGS_SHOWN..].join("\n"));
                        }
                    }
                });
                ui.add_space(6.0);
            }
            if let Some((id, what)) = action {
                if let Some(cf) = app.courses.iter().find(|c| c.id == id).cloned() {
                    match what {
                        "open" => app.open_course(cf, Step::Info),
                        "results" => app.open_course(cf, Step::Results),
                        "copy" => app.copy_to_new_term(&cf),
                        _ => {
                            app.dialog = Some(Dialog::ConfirmDeleteCourse {
                                id,
                                title: format!("{} {}", cf.course.code_and_name, cf.course.term),
                            })
                        }
                    }
                }
            }
            ui.add_space(20.0);
            ui.label(RichText::new(format!("Veriler şu klasörde saklanır: {}", app.storage.root().display())).size(12.0).color(Color32::GRAY));
        });
    });
}

pub fn zoom_buttons(app: &mut App, ui: &mut egui::Ui) {
    let z = app.settings.zoom;
    if ui.add(egui::Button::new(RichText::new("A＋").size(16.0))).on_hover_text("Yazıları büyüt").clicked() {
        app.set_zoom(ui.ctx(), z + 0.1);
    }
    if ui.add(egui::Button::new(RichText::new("A－").size(16.0))).on_hover_text("Yazıları küçült").clicked() {
        app.set_zoom(ui.ctx(), z - 0.1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fedek_core::Course;

    fn course(id: &str, name: &str, term: &str) -> CourseFile {
        let mut cf = CourseFile::new(Course::default());
        cf.id = id.into();
        cf.course.code_and_name = name.into();
        cf.course.term = term.into();
        cf
    }

    fn ids(v: Vec<&CourseFile>) -> Vec<&str> {
        v.into_iter().map(|cf| cf.id.as_str()).collect()
    }

    #[test]
    fn sorts_follow_turkish_alphabet_terms_and_warning_counts() {
        let courses = vec![
            course("a", "İstatistik", "2024-2025 Güz"),
            course("b", "çanak çömlek", "2025-2026 Güz"),
            course("c", "Irak Arkeolojisi", "2024-2025 Bahar"),
            course("d", "Coğrafya", "2025-2026 Güz"),
            course("e", "", ""),
        ];
        let mut w = HashMap::new();
        w.insert("c".to_string(), vec!["x".to_string(); 2]);
        w.insert("d".to_string(), vec!["x".to_string(); 5]);

        assert_eq!(ids(sorted(&courses, &w, CourseSort::Recent)), ["a", "b", "c", "d", "e"]);
        assert_eq!(ids(sorted(&courses, &w, CourseSort::Name)), ["d", "b", "c", "a", "e"]);
        assert_eq!(ids(sorted(&courses, &w, CourseSort::Term)), ["d", "b", "a", "c", "e"]);
        assert_eq!(ids(sorted(&courses, &w, CourseSort::Warnings)), ["d", "c", "a", "b", "e"]);
    }
}
