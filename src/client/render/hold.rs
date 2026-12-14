use super::{canvas, document, game_point, redraw, status, Rect, Stage, STAGE};
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::PointerEvent;

const INITIAL_DELAY_MS: i32 = 350;
const REPEAT_MS: i32 = 90;

pub(super) struct Held {
    pointer_id: i32,
    pub(super) area: Option<Rect>,
    timer: Option<i32>,
}

thread_local! {
    static REPEAT: Closure<dyn Fn()> = Closure::new(repeat);
}

fn schedule(delay: i32) -> Option<i32> {
    REPEAT.with(|callback| {
        web_sys::window()?
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                callback.as_ref().unchecked_ref(),
                delay,
            )
            .ok()
    })
}

impl Stage {
    pub(super) fn stop_hold(&mut self) {
        self.cancel_repeat();
        self.held = None;
    }

    fn cancel_repeat(&mut self) {
        if let Some(timer) = self.held.as_mut().and_then(|h| h.timer.take()) {
            web_sys::window().unwrap().clear_timeout_with_handle(timer);
        }
    }

    fn apply_point(&mut self, area: Rect, delay: i32) -> &'static str {
        let Rect(x, y, _, _) = area;
        let message = self.edit(x, y);
        if matches!(self.points_button(x, y), Some((_, true))) {
            if let Some(held) = &mut self.held {
                held.timer = schedule(delay);
            }
        }
        message
    }
    fn points_button(&self, x: f64, y: f64) -> Option<(Rect, bool)> {
        if self.pending {
            return None;
        }
        self.editor.as_ref()?.points_button(x, y)
    }
}

fn repeat() {
    STAGE.with_borrow_mut(|stage| {
        let Some(area) = stage.held.as_mut().and_then(|held| {
            held.timer = None;
            held.area
        }) else {
            return;
        };
        if document().hidden() {
            stage.stop_hold();
            return;
        }
        stage.apply_point(area, REPEAT_MS);
    });
    redraw();
}

fn press(event: PointerEvent) {
    if !event.is_primary() || event.button() != 0 {
        return;
    }
    let Some((x, y)) = game_point(&event) else {
        return;
    };
    let result = STAGE.with_borrow_mut(|s| {
        s.stop_hold();
        s.consumed_press = false;
        let (area, _) = s.points_button(x, y)?;
        s.consumed_press = true;
        s.pointer = Some((x, y));
        s.held = Some(Held {
            pointer_id: event.pointer_id(),
            area: Some(area),
            timer: None,
        });
        Some(s.apply_point(area, INITIAL_DELAY_MS))
    });
    if let Some(message) = result {
        event.prevent_default();
        let _ = canvas().set_pointer_capture(event.pointer_id());
        status(message);
    }
}

fn release(event: PointerEvent) {
    STAGE.with_borrow_mut(|s| {
        if s.held
            .as_ref()
            .is_some_and(|h| h.pointer_id == event.pointer_id())
        {
            s.stop_hold();
        }
    });
    redraw();
}

fn moved(event: PointerEvent) {
    let message = STAGE.with_borrow_mut(|s| {
        let held = s.held.as_ref()?;
        if held.pointer_id != event.pointer_id() {
            return None;
        }
        let point = game_point(&event);
        let next = point
            .and_then(|(x, y)| s.points_button(x, y))
            .map(|(rect, _)| rect);
        if held.area == next {
            return None;
        }
        s.cancel_repeat();
        s.pointer = point;
        s.held.as_mut()?.area = next;
        Some(next.map_or("", |area| s.apply_point(area, REPEAT_MS)))
    });
    if let Some(message) = message {
        status(message);
    }
}
pub(super) fn listen() -> Result<(), JsValue> {
    let surface = canvas();
    let down = Closure::<dyn FnMut(PointerEvent)>::new(press);
    surface.add_event_listener_with_callback("pointerdown", down.as_ref().unchecked_ref())?;
    down.forget();
    let up = Closure::<dyn FnMut(PointerEvent)>::new(release);
    for event in ["pointerup", "pointercancel", "lostpointercapture"] {
        surface.add_event_listener_with_callback(event, up.as_ref().unchecked_ref())?;
    }
    up.forget();
    let movement = Closure::<dyn FnMut(PointerEvent)>::new(moved);
    surface.add_event_listener_with_callback("pointermove", movement.as_ref().unchecked_ref())?;
    movement.forget();
    let cancel = Closure::<dyn FnMut()>::new(|| {
        STAGE.with_borrow_mut(Stage::stop_hold);
        redraw();
    });
    web_sys::window()
        .unwrap()
        .add_event_listener_with_callback("blur", cancel.as_ref().unchecked_ref())?;
    document()
        .add_event_listener_with_callback("visibilitychange", cancel.as_ref().unchecked_ref())?;
    cancel.forget();
    Ok(())
}
