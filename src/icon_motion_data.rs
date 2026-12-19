//! Vectors compiled by tools/sync_v7_icons.py. Only the index is eager.
//! Each role owns one interned path table shared by Outline (idle + motion) and Solid (active idle + motion).
use flate2::read::ZlibDecoder;
use hayro::kurbo::BezPath;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock};

type Matrix = [f64; 6];

#[derive(Deserialize)]
pub(crate) enum Op {
    Fill(usize, Matrix),
    FillEvenOdd(usize, Matrix),
    Stroke(usize, Matrix, f64),
    Dash(usize, Matrix, f64, f64, Vec<f64>),
    Clip(usize, Matrix),
    Layer(f32),
    Cut,
    End,
}

#[derive(Deserialize)]
struct Encoded {
    ms: u32,
    paths: Vec<String>,
    idle: Vec<Op>,
    frames: Vec<Vec<Op>>,
    #[serde(default)]
    solid_idle: Vec<Op>,
    #[serde(default)]
    solid_frames: Vec<Vec<Op>>,
}

pub(crate) struct Scene {
    pub key: &'static str,
    pub seconds: f64,
    pub paths: Vec<BezPath>,
    pub idle: Vec<Op>,
    pub frames: Vec<Vec<Op>>,
    pub solid_idle: Vec<Op>,
    pub solid_frames: Vec<Vec<Op>>,
}

impl Scene {
    pub(crate) fn rest_ops(&self, solid: bool) -> &[Op] {
        if solid && !self.solid_idle.is_empty() {
            &self.solid_idle
        } else {
            &self.idle
        }
    }

    pub(crate) fn motion_frames(&self, solid: bool) -> &[Vec<Op>] {
        if solid && !self.solid_frames.is_empty() {
            &self.solid_frames
        } else {
            &self.frames
        }
    }
}

struct Entry {
    key: &'static str,
    bytes: &'static [u8],
    scene: OnceLock<Scene>,
}

impl Entry {
    fn load(&self) -> &Scene {
        self.scene.get_or_init(|| {
            let data: Encoded = serde_json::from_reader(ZlibDecoder::new(self.bytes))
                .unwrap_or_else(|e| panic!("{}: {e}", self.key));
            let paths = data
                .paths
                .iter()
                .map(|d| BezPath::from_svg(d).unwrap_or_else(|e| panic!("{}: {d}: {e}", self.key)))
                .collect();
            Scene {
                key: self.key,
                seconds: f64::from(data.ms) / 1000.0,
                paths,
                idle: data.idle,
                frames: data.frames,
                solid_idle: data.solid_idle,
                solid_frames: data.solid_frames,
            }
        })
    }
}

#[derive(Default)]
struct Library {
    ui: HashMap<&'static str, Entry>,
    categories: HashMap<&'static str, Entry>,
}

static LIBRARY: LazyLock<Library> = LazyLock::new(|| {
    let mut data = include_bytes!("../assets/toco-v7.bin")
        .strip_prefix(b"TOCO7\0")
        .expect("Toco v7 header");
    let mut library = Library::default();
    while !data.is_empty() {
        let name_len = u16::from_le_bytes(data[..2].try_into().unwrap()) as usize;
        let payload_len = u32::from_le_bytes(data[2..6].try_into().unwrap()) as usize;
        let (name, tail) = data[6..].split_at(name_len);
        let key = std::str::from_utf8(name).unwrap();
        let (bytes, tail) = tail.split_at(payload_len);
        let entry = Entry {
            key,
            bytes,
            scene: OnceLock::new(),
        };
        let old = if let Some(name) = key.strip_prefix("category/") {
            library.categories.insert(name, entry)
        } else {
            library.ui.insert(key, entry)
        };
        assert!(old.is_none(), "duplicate icon {key}");
        data = tail;
    }
    library
});

pub(crate) fn ui(key: &str) -> &'static Scene {
    LIBRARY.ui[key].load()
}

pub(crate) fn category(key: &str) -> Option<&'static Scene> {
    LIBRARY.categories.get(key).map(Entry::load)
}
