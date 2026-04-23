use eframe::egui;

pub fn test(ctx: &egui::Context) {
    let rect = ctx.used_rect();
    println!("Used rect: {:?}", rect);
}
