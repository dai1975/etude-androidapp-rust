use eframe::egui::Rect;
use eframe::epaint::ColorImage;
use eframe::epaint::Pos2;

pub fn find_dirty_rect(prev: &ColorImage, current: &ColorImage) -> Option<Rect> {
    if prev.size != current.size {
        return Some(Rect::from_min_max(
            Pos2::new(0.0, 0.0),
            Pos2::new(current.size[0] as f32, current.size[1] as f32),
        ));
    }

    let width = current.size[0];
    let height = current.size[1];

    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0;
    let mut max_y = 0;

    let mut changed = false;

    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            if prev.pixels[idx] != current.pixels[idx] {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                changed = true;
            }
        }
    }

    if changed {
        Some(Rect::from_min_max(
            Pos2::new(min_x as f32, min_y as f32),
            Pos2::new((max_x + 1) as f32, (max_y + 1) as f32),
        ))
    } else {
        None
    }
}

pub fn crop_image(img: &ColorImage, rect: Rect) -> Vec<u8> {
    let mut cropped = Vec::new();
    let min_x = rect.min.x as usize;
    let min_y = rect.min.y as usize;
    let max_x = rect.max.x as usize;
    let max_y = rect.max.y as usize;
    let width = img.size[0];

    for y in min_y..max_y {
        for x in min_x..max_x {
            let idx = y * width + x;
            let pixel = img.pixels[idx];
            cropped.push(pixel.r());
            cropped.push(pixel.g());
            cropped.push(pixel.b());
            cropped.push(pixel.a());
        }
    }
    cropped
}

pub fn color_image_to_rgba(img: &ColorImage) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(img.pixels.len() * 4);
    for pixel in &img.pixels {
        rgba.push(pixel.r());
        rgba.push(pixel.g());
        rgba.push(pixel.b());
        rgba.push(pixel.a());
    }
    rgba
}
