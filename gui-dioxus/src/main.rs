mod app;
mod backend;
mod ui;

// ─── Desktop entry (default) ─────────────────────────────────────────────────
#[cfg(feature = "desktop")]
fn main() {
    use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
    use dioxus::prelude::*;

    let cfg = Config::new().with_window(
        WindowBuilder::new()
            .with_title("Video Studio 全能影音下載器")
            .with_inner_size(LogicalSize::new(1100, 750)),
    );

    LaunchBuilder::new().with_cfg(cfg).launch(app::App);
}

// ─── LiveView entry (server-rendered, for headless screenshot / remote UI) ───
#[cfg(feature = "liveview")]
#[tokio::main]
async fn main() {
    use axum::Router;
    use dioxus_liveview::LiveviewRouter;

    let addr = "127.0.0.1:3030";
    let app = Router::new().with_app("/", app::App);

    println!("Video Studio liveview listening on http://{addr}");

    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app.into_make_service())
        .await
        .unwrap();
}
