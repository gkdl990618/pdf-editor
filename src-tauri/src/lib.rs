mod ai;
mod ai_view;
mod commands;
mod engine;
mod office;
mod settings;

use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Emitter, Manager};

struct StartupFiles(Mutex<Vec<String>>);

fn pdf_args(args: &[String]) -> Vec<String> {
    args.iter()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .filter(|a| {
            let p = std::path::Path::new(a);
            p.is_file() && p.extension().map(|e| e.to_string_lossy().eq_ignore_ascii_case("pdf")).unwrap_or(false)
        })
        .cloned()
        .collect()
}

#[tauri::command]
fn startup_files(state: tauri::State<StartupFiles>) -> Vec<String> {
    std::mem::take(&mut *state.0.lock().unwrap())
}

#[tauri::command]
fn app_version(app: tauri::AppHandle) -> String {
    app.package_info().version.to_string()
}

pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            let files = pdf_args(&argv);
            if let Some(w) = app.get_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
            if !files.is_empty() {
                let _ = app.emit("open-files", files);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .manage(StartupFiles(Mutex::new(pdf_args(&args))))
        .register_asynchronous_uri_scheme_protocol("pdfpage", |_ctx, request, responder| {
            let path = request.uri().path().to_string();
            tauri::async_runtime::spawn_blocking(move || {
                let resp = match commands::render_for_protocol(&path) {
                    Ok(png) => tauri::http::Response::builder()
                        .status(200)
                        .header("Content-Type", "image/png")
                        .header("Cache-Control", "max-age=31536000, immutable")
                        .header("Access-Control-Allow-Origin", "*")
                        .body(png)
                        .unwrap(),
                    Err(e) => tauri::http::Response::builder()
                        .status(404)
                        .header("Content-Type", "text/plain; charset=utf-8")
                        .header("Access-Control-Allow-Origin", "*")
                        .body(e.into_bytes())
                        .unwrap(),
                };
                responder.respond(resp);
            });
        })
        .setup(|app| {
            settings::init(app.handle());
            let mut dirs: Vec<PathBuf> = Vec::new();
            if let Ok(r) = app.path().resource_dir() {
                dirs.push(r.clone());
                dirs.push(r.join("pdfium"));
            }
            if let Ok(exe) = std::env::current_exe() {
                if let Some(d) = exe.parent() {
                    dirs.push(d.to_path_buf());
                }
            }
            dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("pdfium"));
            let _ = commands::ENGINE.set(engine::Engine::start(dirs));
            pdfcore::fonts::warm_up();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            startup_files,
            app_version,
            commands::open_document,
            commands::new_document,
            commands::create_from_images,
            commands::close_document,
            commands::doc_info,
            commands::save_document,
            commands::undo,
            commands::redo,
            commands::set_view_rotation,
            commands::doc_properties,
            commands::page_text,
            commands::search_text,
            commands::text_in_rects,
            commands::pages_text,
            commands::page_annots,
            commands::create_annot,
            commands::update_annot,
            commands::delete_annots,
            commands::erase_ink,
            commands::generate_memos,
            commands::page_objects,
            commands::add_object,
            commands::update_object,
            commands::delete_object,
            commands::page_links,
            commands::get_outline,
            commands::set_outline,
            commands::auto_outline,
            commands::rotate_pages,
            commands::delete_pages,
            commands::move_pages,
            commands::insert_blank,
            commands::insert_pdf,
            commands::replace_pages,
            commands::extract_pages,
            commands::split_document,
            commands::split_page_regions,
            commands::crop_pages,
            commands::resize_pages,
            commands::get_page_labels,
            commands::set_page_labels,
            commands::get_page_boxes,
            commands::set_page_box,
            commands::merge_files,
            commands::compress_files,
            commands::compress_open_document,
            commands::add_decoration,
            commands::list_decorations,
            commands::remove_decorations,
            commands::update_decoration,
            commands::list_fonts,
            commands::copy_region,
            commands::save_region,
            commands::export_images,
            commands::export_text,
            commands::list_attachments,
            commands::save_attachment,
            commands::extract_attachment_temp,
            commands::print_prepare,
            commands::print_native,
            commands::set_security,
            commands::get_security,
            commands::batch_run,
            commands::compare_docs,
            commands::ocr_pages,
            commands::office_status,
            commands::convert_to_pdf,
            commands::export_office,
            commands::list_pdfs,
            commands::page_fields,
            commands::set_field_value,
            commands::add_field,
            commands::move_field,
            commands::delete_field,
            commands::text_lines,
            commands::replace_text,
            commands::clip_copy_annot,
            commands::clip_paste_annot,
            commands::object_image_temp,
            commands::clipboard_image_temp,
            commands::image_size,
            settings::get_settings,
            settings::set_settings,
            settings::store_asset,
            settings::write_text_file,
            ai::ai_prepare,
            ai::clipboard_set_text,
            ai::clipboard_get_text,
            ai_view::ai_view_set,
            ai_view::ai_view_new_chat,
            ai_view::ai_view_focus,
            ai_view::ai_view_reload,
            ai_view::ai_view_open_external,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PDF editor");
}
