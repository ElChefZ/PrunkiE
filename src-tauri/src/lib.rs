mod agent;
mod commands;
mod error;
mod files;
mod keystore;
mod local;
mod native;
mod projects;
mod providers;
mod sandbox;
mod security;
mod server;
mod skills;
mod speech;
mod web;
mod storage;
mod stream;

/// A janela só mostra o próprio app: qualquer navegação para fora é recusada.
fn nav_guard<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("nav-guard")
        .on_navigation(|_webview, url| {
            let host = url.host_str().unwrap_or("");
            url.scheme() == "tauri"
                || matches!(host, "tauri.localhost" | "ipc.localhost")
                || (cfg!(debug_assertions) && host == "localhost")
        })
        .build()
}

pub fn run() {
    tauri::Builder::default()
        .plugin(nav_guard())
        .setup(|app| {
            use tauri::Manager;
            native::init(&app.path().app_data_dir()?);
            server::init(&app.path().app_data_dir()?);
            Ok(())
        })
        .manage(providers::Registry::new())
        .manage(commands::Inflight::default())
        .invoke_handler(tauri::generate_handler![
            commands::list_providers,
            commands::list_models,
            commands::set_api_key,
            commands::delete_api_key,
            commands::send_message,
            commands::cancel_message,
            commands::save_handoff,
            commands::load_memory,
            commands::save_memory,
            commands::data_places,
            commands::open_place,
            commands::save_presets_file,
            files::extract_text,
            projects::projects_list,
            projects::project_add,
            projects::project_create,
            web::web_research,
            web::web_read,
            web::repo_fetch,
            web::review_findings,
            speech::speech_voices,
            speech::speech_say,
            native::native_audio,
            native::voice::voice_state,
            native::voice::voice_download,
            native::voice::voice_say,
            native::voice::voice_hear,
            native::image::image_models,
            native::image::image_download,
            native::image::image_delete,
            native::image::image_generate,
            native::image::image_cancel,
            native::image::image_read,
            agent::agent_list,
            agent::agent_read,
            agent::agent_write,
            agent::agent_exists,
            agent::agent_run,
            agent::project_save_files,
            agent::project_path,
            projects::project_ensure,
            server::server_get,
            server::server_set,
            server::server_new_token,
            web::open_url,
            projects::project_chat_save,
            projects::project_chat_delete,
            projects::project_info,
            projects::project_delete,
            projects::project_open,
            projects::project_search,
            projects::project_study_plan,
            projects::project_piece,
            projects::project_note_save,
            projects::project_notes,
            skills::skills_list,
            skills::skill_save,
            skills::skill_delete,
            storage::save_conversation,
            storage::load_conversation,
            storage::delete_conversation,
            storage::list_conversations,
            storage::export_markdown,
            storage::load_index,
            storage::save_index,
            local::ollama_status,
            local::ollama_list,
            local::ollama_pull,
            local::ollama_delete,
            local::ollama_vision,
            local::embed,
            security::scan_model,
            native::native_list,
            native::native_delete,
            native::native_folders,
            native::native_folder_add,
            native::native_folder_remove,
            native::native_pick_folder,
            native::native_scan,
            native::native_search,
            native::native_files,
            native::native_download,
            native::native_status,
            native::native_unload,
            native::native_turbo,
            native::native_warm,
            native::native_bench,
            native::native_ranking, native::native_fix, native::native_vision, native::native_tune,
        ])
        .run(tauri::generate_context!())
        .expect("falha ao iniciar o PrunkiE");
}
