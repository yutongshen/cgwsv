use crate::document;
use serde_json::Value;
use std::cell::RefCell;
use wasm_bindgen::{prelude::*, JsCast};
#[wasm_bindgen(module = "/playback.js")]
extern "C" {
    #[wasm_bindgen(js_name = setMusic)]
    fn set_music(url: &str, volume: f64, repeat: bool, start: f64, end: f64);
    #[wasm_bindgen(js_name = resumeAudio)]
    fn resume_audio();
    #[wasm_bindgen(js_name = playEffect)]
    fn play_effect(url: &str);
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub(super) enum Cue {
    Select,
    Confirm,
    Back,
    Warning,
    EnterCharacter,
    Dialog,
}

impl Cue {
    fn file(self) -> &'static str {
        match self {
            Self::Select => "se/cgsys00.wav",
            Self::Confirm => "se/cgsys02.wav",
            Self::Back => "se/cgsys03.wav",
            Self::Warning => "se/cgsys04.wav",
            Self::EnterCharacter => "se/cgsys08.wav",
            Self::Dialog => "se/cgsys25.wav",
        }
    }
}

thread_local! {
    static CATALOG: RefCell<Value> = const { RefCell::new(Value::Null) };
}

pub(super) fn music(track: u8) {
    CATALOG.with_borrow(|catalog| {
        let entry = &catalog["tracks"][track.to_string()];
        if let Some(url) = entry["url"].as_str() {
            set_music(
                url,
                entry["volume"].as_f64().unwrap_or(90.) / 100.,
                entry["loop"].as_bool().unwrap_or(true),
                entry["loopPoints"][0].as_f64().unwrap_or_default(),
                entry["loopPoints"][1].as_f64().unwrap_or_default(),
            );
        }
    });
}

pub(super) fn effect(cue: Cue) {
    CATALOG.with_borrow(|catalog| {
        if let Some(url) = catalog["files"][cue.file()].as_str() {
            play_effect(url);
        }
    });
}

pub(super) fn start() -> Result<(), JsValue> {
    let json = document()
        .get_element_by_id("audio-catalog")
        .and_then(|n| n.text_content())
        .unwrap_or_default();
    let catalog = serde_json::from_str(&json).map_err(|_| JsValue::from_str("無法讀取音訊索引"))?;
    CATALOG.set(catalog);
    let gesture = Closure::<dyn FnMut()>::new(resume_audio);
    for event in ["pointerup", "keydown", "click"] {
        document().add_event_listener_with_callback(event, gesture.as_ref().unchecked_ref())?;
    }
    gesture.forget();
    Ok(())
}
