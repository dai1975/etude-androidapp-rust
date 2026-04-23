use makepad_widgets::*;

pub trait WindowRefExt {
    fn set_pass(&self, cx: &mut Cx, pass: &DrawPass);
}

impl WindowRefExt for WindowRef {
    fn set_pass(&self, cx: &mut Cx, pass: &DrawPass) {
        if let Some(window_id) = self.window_id() {
            cx.windows[window_id].main_pass_id = Some(pass.draw_pass_id());
            cx.passes[pass.draw_pass_id()].parent = CxDrawPassParent::Window(window_id);
        }
    }
}
