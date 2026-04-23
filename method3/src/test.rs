use eframe::egui;

pub fn test_screenshot(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
    ctx.input(|i| {
        for event in &i.events {
            if let egui::Event::Screenshot { image, .. } = event {
                println!("Got screenshot! {}x{}", image.width(), image.height());
            }
        }
    });
}
