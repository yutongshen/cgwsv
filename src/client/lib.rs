mod audio;
mod render;

use std::cell::RefCell;
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{Document, Event, HtmlInputElement, MessageEvent, WebSocket};
use wire::{Event as ServerEvent, Login};

thread_local! {
    static STAGED: RefCell<Option<Login>> = const { RefCell::new(None) };
    static CONNECTION: RefCell<Option<WebSocket>> = const { RefCell::new(None) };
}

fn document() -> Document {
    web_sys::window().unwrap().document().unwrap()
}

fn input(id: &str) -> HtmlInputElement {
    document()
        .get_element_by_id(id)
        .unwrap()
        .dyn_into()
        .unwrap()
}

fn status(text: &str) {
    document()
        .get_element_by_id("status")
        .unwrap()
        .set_text_content(Some(text));
    render::redraw();
}

fn busy(active: bool) {
    input("submit").set_disabled(active);
    render::redraw();
}

fn command(command: wire::RosterCommand) -> bool {
    CONNECTION.with_borrow(|socket| {
        socket.as_ref().is_some_and(|ws| {
            serde_json::to_string(&command).is_ok_and(|text| ws.send_with_str(&text).is_ok())
        })
    })
}

fn logout() {
    CONNECTION.with_borrow_mut(|slot| {
        if let Some(ws) = slot.take() {
            let _ = ws.close();
        }
    });
    STAGED.with_borrow_mut(Option::take);
    input("password").set_value("");
    busy(false);
    render::login();
    status("");
}

fn current(event: &Event) -> bool {
    CONNECTION.with_borrow(|socket| {
        socket.as_ref().is_some_and(|ws| {
            event
                .target()
                .is_some_and(|target| JsValue::from(target) == JsValue::from(ws.clone()))
        })
    })
}

#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    let form = document().get_element_by_id("login").unwrap();
    let open = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
        if !current(&event) {
            return;
        }
        let Some(command) = STAGED.with_borrow_mut(Option::take) else {
            return;
        };
        let ws: WebSocket = event.target().unwrap().unchecked_into();
        if ws
            .send_with_str(&serde_json::to_string(&command).unwrap())
            .is_err()
        {
            let _ = ws.close();
            status("無法傳送登入要求，請重試。");
        }
    });
    let message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
        if !current(&event) {
            return;
        }
        let Some(json) = event.data().as_string() else {
            return;
        };
        match serde_json::from_str::<ServerEvent>(&json) {
            Ok(ServerEvent::Characters(characters)) => {
                if render::characters(characters).is_err() {
                    status("無法顯示角色選擇畫面。");
                }
            }
            Ok(ServerEvent::Error(reason)) => {
                render::retry();
                status(&reason);
                if !render::authenticated() {
                    busy(false);
                }
            }
            Err(_) => {
                status("伺服器回覆格式異常。");
                busy(false);
            }
        }
    });
    let closed = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
        if !current(&event) {
            return;
        }
        STAGED.with_borrow_mut(Option::take);
        if render::awaiting_change() {
            status("連線已中斷，請重新登入確認角色清單。");
        } else if input("submit").disabled() || render::authenticated() {
            status("連線已中斷，請重新登入。");
        }
        busy(false);
        render::login();
        CONNECTION.with_borrow_mut(|slot| *slot = None);
    });
    let submit = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
        event.prevent_default();
        audio::effect(audio::Cue::Confirm);
        let location = web_sys::window().unwrap().location();
        let scheme = if location.protocol().unwrap() == "https:" {
            "wss"
        } else {
            "ws"
        };
        let Ok(ws) = WebSocket::new(&format!("{scheme}://{}/ws/v1", location.host().unwrap()))
        else {
            status("無法建立連線。");
            return;
        };
        STAGED.with_borrow_mut(|slot| {
            *slot = Some(Login {
                account: input("account").value(),
                password: input("password").value(),
            })
        });
        input("password").set_value("");
        ws.set_onopen(Some(open.as_ref().unchecked_ref()));
        ws.set_onmessage(Some(message.as_ref().unchecked_ref()));
        ws.set_onclose(Some(closed.as_ref().unchecked_ref()));
        CONNECTION.with_borrow_mut(|slot| {
            if let Some(old) = slot.replace(ws) {
                let _ = old.close();
            }
        });
        busy(true);
        status("正在登入…");
    });
    form.add_event_listener_with_callback("submit", submit.as_ref().unchecked_ref())?;
    submit.forget();
    audio::start()?;
    render::start()?;
    status("");
    busy(false);
    Ok(())
}
