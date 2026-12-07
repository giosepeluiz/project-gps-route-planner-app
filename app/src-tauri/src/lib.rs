//! Casca Tauri: janela, comandos e (nas próximas fases) plugins nativos.
//! A lógica fica toda em `rotas-core`; aqui só se valida a entrada e se
//! repassa ao motor.

mod commands;
mod engine;
mod library_cmds;
mod location;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // Nos computadores, clicar num link com o app já aberto foca a janela atual e entrega a URL a ela.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
        let urls: Vec<String> = argv
            .into_iter()
            .skip(1)
            .filter(|arg| rotas_core::share_link::is_shared_app_url(arg))
            .collect();
        if !urls.is_empty() {
            if let Some(pending) = app.try_state::<commands::PendingUrls>() {
                if let Ok(mut guard) = pending.0.lock() {
                    guard.extend(urls.iter().cloned());
                }
            }
            use tauri::Emitter;
            let _ = app.emit("deep-link://new-url", urls);
        }
    }));
    let builder = builder
        .plugin(tauri_plugin_opener::init())
        // Abrir links de rota (https://rotas.arqueirover.de/…, rotas://… e routes://…) no app.
        .plugin(tauri_plugin_deep_link::init())
        // Android: a notificação fixa que mantém a viagem rodando com a tela apagada.
        .plugin(tauri_plugin_trip_service::init());
    // No celular a localização vem do plugin oficial (a do WebView não serve num app).
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_geolocation::init());
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_dialog::init());
    builder
        .setup(|app| {
            #[cfg(desktop)]
            let initial_urls: Vec<String> = std::env::args()
                .skip(1)
                .filter(|arg| rotas_core::share_link::is_shared_app_url(arg))
                .collect();
            #[cfg(not(desktop))]
            let initial_urls: Vec<String> = Vec::new();
            app.manage(commands::PendingUrls(std::sync::Mutex::new(initial_urls)));

            // Windows (inclusive portátil) e Linux (AppImage): registra rotas:// e routes:// no sistema.
            #[cfg(any(windows, target_os = "linux"))]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let _ = app.deep_link().register_all();
            }

            let data_dir = app.path().app_data_dir().ok();
            app.manage(engine::Engine::new(data_dir.as_deref()));
            // Biblioteca de rotas salvas (banco local e pasta saved_maps).
            app.manage(library_cmds::LibraryState::init(app.handle()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            library_cmds::library_info,
            library_cmds::library_save,
            library_cmds::library_list,
            library_cmds::library_list_grouped,
            library_cmds::library_recent,
            library_cmds::library_get,
            library_cmds::library_set_enabled,
            library_cmds::library_set_meta,
            library_cmds::library_map,
            library_cmds::library_optimize,
            library_cmds::library_set_dir,
            library_cmds::library_reset_dir,
            library_cmds::library_open_dir,
            library_cmds::library_get_window,
            library_cmds::library_save_window,
            library_cmds::library_get_value,
            library_cmds::library_set_value,
            library_cmds::arrival_windows,
            library_cmds::pick_data_folder,
            commands::engine_version,
            commands::service_status,
            commands::solve_order,
            commands::plan_route,
            commands::resolve_place,
            commands::reverse_place,
            commands::area_label,
            commands::suggest_places,
            commands::google_maps_links,
            commands::navigation_links,
            commands::take_pending_urls,
            commands::parse_shared_route,
            commands::parse_shared_url,
            commands::shared_route_path,
            commands::ai_review,
            commands::ai_parse_places,
            commands::reorder_rows,
            commands::judge_suggestion,
            commands::locks_from_suggestion,
            commands::normalize_breaks,
            location::device_location,
            commands::trip_start,
            commands::trip_fix,
            commands::trip_set_route,
            commands::check_update,
            commands::download_update,
            commands::launch_installer,
            commands::trip_replace,
            commands::trip_report,
            commands::trip_report_available,
            commands::send_trip_report,
            commands::trip_pause,
            commands::trip_resume,
            commands::trip_answer_leave,
            commands::trip_finish,
            commands::save_report,
        ])
        .run(tauri::generate_context!())
        .expect("não foi possível iniciar o Planejador de Rotas");
}
