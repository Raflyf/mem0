#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ambient;
mod api;
mod app;
mod config;
mod graph;
mod model;
mod theme;
mod update;
mod views;
mod widgets;

use std::sync::Arc;

#[cfg(windows)]
fn attach_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    // Release builds use the Windows GUI subsystem. CLI flags still print
    // into the launching terminal when one is attached.
    unsafe {
        AttachConsole(u32::MAX);
    }
}

#[cfg(not(windows))]
fn attach_console() {}

fn main() -> eframe::Result {
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        attach_console();
        println!("mem0-monitor {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if std::env::args().any(|a| a == "--check-update") {
        attach_console();
        match update::check_for_update() {
            Ok(check) => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&check).unwrap_or_default()
                );
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("update check failed: {err}");
                std::process::exit(2);
            }
        }
    }
    if std::env::args().any(|a| a == "--selftest") {
        attach_console();
        let cfg = config::Config::load();
        let snap = api::fetch_snapshot(&cfg);
        let report = serde_json::json!({
            "app_version": update::current_version(),
            "conn": format!("{:?}", snap.conn.unwrap_or(model::Conn::Unknown)),
            "health_version": snap.health.as_ref().and_then(|h| h.version.clone()),
            "total": snap.memories_total,
            "memories_loaded": snap.memories.len(),
            "requests_loaded": snap.requests.len(),
            "entities_loaded": snap.entities.len(),
            "vps_state": snap.vps.as_ref().and_then(|v| v.state.clone()),
            "vps_uptime_since": snap.vps.as_ref().and_then(|v| v.run_started_at.clone()),
            "latency_ms": snap.latency_ms,
            "errors": snap.errors,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_default()
        );
        let healthy = snap.conn == Some(model::Conn::Online) && snap.memories_total > 0;
        std::process::exit(if healthy { 0 } else { 2 });
    }

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Mem0 Monitor")
            .with_inner_size([1240.0, 790.0])
            .with_min_inner_size([1060.0, 680.0])
            // Transparent-capable surface for the Acrylic Glass theme (native
            // blur backdrop); opaque themes paint every pixel over it.
            .with_transparent(true)
            .with_icon(Arc::new(build_icon())),
        // Glow/OpenGL is the lightest backend for this 2D UI: no depth or
        // stencil buffers and no MSAA (egui feathers its own shapes).
        renderer: eframe::Renderer::Glow,
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        ..Default::default()
    };
    eframe::run_native(
        "mem0-monitor",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}

fn build_icon() -> eframe::egui::IconData {
    let size = 64u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let bg = (14, 17, 15);
    let ring = (132, 158, 74);
    let eye = (214, 255, 107);
    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            if !rounded_rect(px, py, 2.0, 2.0, 60.0, 60.0, 12.0) {
                continue;
            }
            let mut color = bg;
            for (cx, cy, r) in [
                (17.0f32, 32.0f32, 4.2f32),
                (32.0, 32.0, 6.0),
                (47.0, 32.0, 4.2),
            ] {
                let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
                if d <= r {
                    color = if d <= r - 1.6 { eye } else { ring };
                }
            }
            let idx = ((y * size + x) * 4) as usize;
            rgba[idx] = color.0;
            rgba[idx + 1] = color.1;
            rgba[idx + 2] = color.2;
            rgba[idx + 3] = 255;
        }
    }
    eframe::egui::IconData {
        rgba,
        width: size,
        height: size,
    }
}

fn rounded_rect(px: f32, py: f32, x0: f32, y0: f32, w: f32, h: f32, r: f32) -> bool {
    let x1 = x0 + w;
    let y1 = y0 + h;
    if px < x0 || px > x1 || py < y0 || py > y1 {
        return false;
    }
    let cx = px.clamp(x0 + r, x1 - r);
    let cy = py.clamp(y0 + r, y1 - r);
    (px - cx).powi(2) + (py - cy).powi(2) <= r * r
}
