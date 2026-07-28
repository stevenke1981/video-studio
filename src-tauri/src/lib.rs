mod backend;
mod commands;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::initialize,
            commands::update_tools,
            commands::fetch_info,
            commands::parse_playlist,
            commands::start_download,
            commands::stop_download,
            commands::open_output_folder,
            commands::probe_media,
            commands::open_containing_folder,
            commands::split_by_chapters,
            commands::split_by_ranges,
            commands::split_by_scenes,
            commands::split_by_interval,
            commands::extract_thumbnails,
            commands::export_concat,
            commands::get_settings,
            commands::set_settings,
            commands::tts_synthesize,
            commands::voice_clone_synthesize,
            commands::asr_transcribe,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Video Studio 全能影音下載器");
}
