use eframe::egui;

pub fn test(ctx: &egui::Context, frame: &mut eframe::Frame) {
    if let Some(wgpu_state) = frame.wgpu_render_state() {
        let device = &wgpu_state.device;
        let queue = &wgpu_state.queue;
        // Check if we can get the surface texture or target texture
    }
}
