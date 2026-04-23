use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug)]
pub enum Message {
    FullFrame {
        width: u32,
        height: u32,
        pixels: Vec<u8>, // RGBA
    },
    DeltaFrame {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        pixels: Vec<u8>, // RGBA
    },
}
