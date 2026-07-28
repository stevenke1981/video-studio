mod backend;
mod commands;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running Video Studio 全能影音下載器");
}
