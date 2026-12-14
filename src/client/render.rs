mod appearance;
mod editor;
mod hold;
use super::{document, input, status};
use crate::audio::{self, Cue};
use appearance::{Look, Part};
use editor::Editor;
use std::{cell::RefCell, collections::HashMap};
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{
    CanvasRenderingContext2d as Context, HtmlCanvasElement, HtmlImageElement, KeyboardEvent,
    MouseEvent,
};
use wire::Character;

const WIDTH: f64 = 640.;
const HEIGHT: f64 = 480.;
#[derive(Clone, Copy, PartialEq)]
struct Rect(f64, f64, f64, f64);
impl Rect {
    fn contains(self, x: f64, y: f64) -> bool {
        x >= self.0 && x < self.0 + self.2 && y >= self.1 && y < self.1 + self.3
    }
    fn field(self, id: &str) -> Result<(), JsValue> {
        input(id).set_attribute(
            "style",
            &format!(
                "left:{}%;top:{}%;width:{}%;height:{}%",
                self.0 * 100. / WIDTH,
                self.1 * 100. / HEIGHT,
                self.2 * 100. / WIDTH,
                self.3 * 100. / HEIGHT
            ),
        )
    }
}
const ACCOUNT: Rect = Rect(249., 334., 210., 25.);
const PASSWORD: Rect = Rect(249., 368., 210., 25.);
const LOGIN: Rect = Rect(390., 406., 68., 17.);
const BACK: Rect = Rect(534., 438., 68., 17.);
const PREV: Rect = Rect(42., 448., 12., 13.);
const NEXT: Rect = Rect(112., 448., 12., 13.);
fn card(column: usize) -> Rect {
    Rect(10. + 315. * column as f64, 53., 308., 321.)
}

fn select_button(column: usize) -> Rect {
    Rect(card(column).0 + 82., 321., 68., 17.)
}

fn delete_button(column: usize) -> Rect {
    Rect(card(column).0 + 156., 321., 68., 17.)
}
fn create_button(column: usize) -> Rect {
    Rect(card(column).0 + 119., 321., 68., 17.)
}

fn pages(chars: &[Character]) -> Vec<u32> {
    let mut pages: Vec<_> = (0..wire::CREATION_SLOTS.div_ceil(2))
        .chain(chars.iter().map(|c| c.slot / 2))
        .collect();
    pages.sort_unstable();
    pages.dedup();
    pages
}

// Rows in the native button image; columns are normal, disabled and highlighted.
#[repr(u8)]
#[derive(Clone, Copy)]
enum Button {
    Login,
    Delete,
    Create,
    Back,
    Prev,
    Next,
}

#[derive(Default)]
struct Stage {
    animation_start: f64,
    preview_direction: u8,
    editor: Option<Editor>,
    held: Option<hold::Held>,
    consumed_press: bool,
    pending: bool,
    roster: Option<Vec<Character>>,
    page: usize,
    pointer: Option<(f64, f64)>,
    selected: Option<usize>,
    looks: HashMap<u64, Look>,
    images: HashMap<String, HtmlImageElement>,
}
type Sequence = Vec<(u32, u16)>;
type TurnCatalog = (HashMap<u32, (String, usize)>, Vec<Sequence>);
type MotionClips = [Vec<(u32, u16)>; 2];

thread_local! {
    static STAGE: RefCell<Stage> = RefCell::new(Stage::default());
    static MOTIONS: HashMap<u32, (String, MotionClips)> = serde_json::from_str(include_str!("../../assets/art/motion/frames.json")).expect("motion atlas index");
    static TURNS: TurnCatalog = serde_json::from_str(include_str!("../../assets/art/turn/frames.json")).expect("preview directions");
    static IMAGE_READY: Closure<dyn Fn()> = Closure::new(redraw);
}
fn canvas() -> HtmlCanvasElement {
    document()
        .get_element_by_id("game")
        .expect("game canvas")
        .unchecked_into()
}

impl Stage {
    fn load(&mut self, url: String) -> Result<(), JsValue> {
        if self.images.contains_key(&url) {
            return Ok(());
        }
        let img = HtmlImageElement::new()?;
        IMAGE_READY.with(|loaded| img.set_onload(Some(loaded.as_ref().unchecked_ref())));
        img.set_src(&url);
        self.images.insert(url, img);
        Ok(())
    }
    fn picture(&self, ctx: &Context, url: &str, x: f64, y: f64) {
        if let Some(img) = self.images.get(url).filter(|i| i.natural_width() > 0) {
            let _ = ctx.draw_image_with_html_image_element(img, x, y);
        }
    }
    fn sprite(&self, ctx: &Context, kind: &str, id: u32, target: Rect) {
        if let Some(img) = self
            .images
            .get(&atlas(kind, id))
            .filter(|i| i.natural_width() > 0)
        {
            let _ = ctx
                .draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
                    img,
                    f64::from(id % 25) * target.2,
                    0.,
                    target.2,
                    target.3,
                    target.0,
                    target.1,
                    target.2,
                    target.3,
                );
        }
    }
    fn motion(&self, ctx: &Context, id: u32, x: f64, y: f64, preview: bool) {
        let direction = if preview { self.preview_direction } else { 5 };
        let Some(url) = facing_url(id, direction) else {
            self.sprite(ctx, "body", id, Rect(x - 64., y - 111., 128., 128.));
            return;
        };
        let Some(image) = self.images.get(&url).filter(|i| i.natural_width() > 0) else {
            return;
        };
        let paint = |sequence: &Sequence| {
            let Some(&(duration, _)) = sequence.last() else {
                return;
            };
            let time =
                (js_sys::Date::now() - self.animation_start).rem_euclid(f64::from(duration)) as u32;
            let frame = sequence[sequence.partition_point(|&(end, _)| end <= time)].1;
            let _ = ctx
                .draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
                    image,
                    f64::from(frame % 8) * 160.,
                    f64::from(frame / 8) * 160.,
                    160.,
                    160.,
                    x - 80.,
                    y - 128.,
                    160.,
                    160.,
                );
        };
        if direction == 5 {
            MOTIONS.with(|catalog| {
                if let Some((_, clips)) = catalog.get(&id) {
                    paint(&clips[usize::from(preview)]);
                }
            });
        } else {
            TURNS.with(|(entries, sequences)| {
                if let Some((_, clip)) = entries.get(&(id * 8 + u32::from(direction))) {
                    paint(&sequences[*clip]);
                }
            });
        }
    }
    fn draw_roster(&self, ctx: &Context, chars: &[Character]) {
        let pages = pages(chars);
        self.picture(ctx, "art/roster.png", 0., 0.);
        for col in 0..2 {
            let rect = card(col);
            let x = rect.0;
            let slot = pages[self.page] * 2 + col as u32;
            self.picture(ctx, "art/slot.png", x, rect.1);
            self.picture(ctx, "art/summary.png", x + 53., 78.);
            if let Some((i, ch)) = chars.iter().enumerate().find(|(_, c)| c.slot == slot) {
                let look = &self.looks[&ch.number];
                for (rect, button, _, _) in look.arrows(col) {
                    self.button(ctx, rect, button, true, false);
                }
                self.sprite(
                    ctx,
                    "face",
                    look.part(Part::Face).current(),
                    Rect(x + 172., 81., 64., 72.),
                );
                self.motion(
                    ctx,
                    look.part(Part::Body).current(),
                    163. + 315. * col as f64,
                    292.,
                    false,
                );
                for (text, dx, y, max) in [
                    (&ch.name, x + 63., 105., 92.),
                    (&ch.level.to_string(), x + 125., 147., 38.),
                    (&ch.login_count.to_string(), x + 164., 168., 69.),
                    (&ch.job, x + 103., 189., 126.),
                ] {
                    ink(ctx, text, dx, y, max);
                }
                self.button(
                    ctx,
                    select_button(col),
                    Button::Login,
                    true,
                    self.selected == Some(i),
                );
                self.button(ctx, delete_button(col), Button::Delete, true, false);
            } else {
                self.button(
                    ctx,
                    create_button(col),
                    Button::Create,
                    slot < wire::CREATION_SLOTS,
                    false,
                );
            }
        }
        if self.page > 0 {
            self.button(ctx, PREV, Button::Prev, true, false);
        }
        if self.page + 1 < pages.len() {
            self.button(ctx, NEXT, Button::Next, true, false);
        }
        self.button(ctx, BACK, Button::Back, true, false);
    }
    fn draw_login(&self, ctx: &Context) {
        self.picture(ctx, "art/login.png", 0., 0.);
        fill(ctx, Rect(170., 320., 304., 120.), "#716877");
        fill(ctx, Rect(172., 322., 300., 116.), "#f0e9dc");
        for (rect, label) in [(ACCOUNT, "帳號"), (PASSWORD, "密碼")] {
            fill(ctx, rect, "#857589");
            fill(
                ctx,
                Rect(rect.0 + 1., rect.1 + 1., rect.2 - 2., rect.3 - 2.),
                "#fffcf4",
            );
            ink(ctx, label, 193., rect.1 + 17., 48.);
        }
        self.button(
            ctx,
            LOGIN,
            Button::Login,
            !input("submit").disabled(),
            false,
        );
    }
    fn button(&self, ctx: &Context, r: Rect, kind: Button, enabled: bool, selected: bool) {
        let Some(img) = self
            .images
            .get("art/buttons.png")
            .filter(|img| img.natural_width() > 0)
        else {
            return;
        };
        let hovered = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
        let column = if !enabled {
            1.
        } else if selected || hovered {
            2.
        } else {
            0.
        };
        let _ = ctx.draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
            img,
            column * 68.,
            f64::from(kind as u8) * 17.,
            r.2,
            r.3,
            r.0,
            r.1,
            r.2,
            r.3,
        );
    }
    fn paint(&self, ctx: &Context) {
        ctx.set_image_smoothing_enabled(false);
        fill(ctx, Rect(0., 0., WIDTH, HEIGHT), "#fff");
        match &self.roster {
            Some(chars) => {
                if !matches!(self.editor, Some(Editor::Create(..))) {
                    self.draw_roster(ctx, chars);
                }
                if let Some(editor) = &self.editor {
                    editor.paint(self, ctx);
                }
            }
            None => self.draw_login(ctx),
        }
        let message = document()
            .get_element_by_id("status")
            .and_then(|n| n.text_content())
            .unwrap_or_default();
        if !message.is_empty() {
            let area = if self.roster.is_some() {
                Rect(161., 445., 374., 21.)
            } else {
                Rect(0., 460., 640., 20.)
            };
            fill(ctx, area, "#29232f");
            ctx.set_fill_style_str("#fff4cc");
            ctx.set_font("14px MingLiU, serif");
            let _ = ctx.fill_text_with_max_width(&message, area.0 + 6., area.1 + 15., area.2 - 12.);
        }
    }
}
fn motion_url(id: u32) -> Option<String> {
    MOTIONS.with(|catalog| {
        catalog
            .get(&id)
            .map(|(hash, _)| format!("art/motion/{id}-{hash}.png"))
    })
}
fn facing_url(id: u32, direction: u8) -> Option<String> {
    if direction == 5 {
        return motion_url(id);
    }
    TURNS.with(|(entries, _)| {
        entries
            .get(&(id * 8 + u32::from(direction)))
            .map(|(hash, _)| format!("art/turn/{id}-{direction}-{hash}.png"))
    })
}
fn atlas(kind: &str, id: u32) -> String {
    format!("art/{kind}/{}.png", id / 25)
}
fn fill(ctx: &Context, r: Rect, color: &str) {
    ctx.set_fill_style_str(color);
    ctx.fill_rect(r.0, r.1, r.2, r.3);
}
fn ink(ctx: &Context, text: &str, x: f64, y: f64, max: f64) {
    ctx.set_font("bold 13px MingLiU, serif");
    ctx.set_fill_style_str("#443039");
    let _ = ctx.fill_text_with_max_width(text, x, y, max);
}
pub(super) fn redraw() {
    if let Ok(Some(context)) = canvas().get_context("2d") {
        STAGE.with_borrow(|s| s.paint(&context.unchecked_into()));
    }
}
pub(super) fn login() {
    audio::music(42);
    STAGE.with_borrow_mut(|s| {
        s.close_editor();
        s.roster = None;
        s.looks.clear();
        s.page = 0;
        s.selected = None;
        s.images.retain(|url, _| {
            !url.starts_with("art/face/")
                && !url.starts_with("art/body/")
                && !url.starts_with("art/motion/")
        });
    });
    let _ = document()
        .get_element_by_id("login")
        .unwrap()
        .remove_attribute("hidden");
    redraw();
}
pub(super) fn characters(chars: Vec<Character>) -> Result<(), JsValue> {
    audio::music(17);
    let empty = chars.is_empty();
    let result = STAGE.with_borrow(|s| match &s.editor {
        Some(Editor::Create(..)) => "角色已建立。",
        Some(Editor::Delete { .. }) => "角色已刪除。",
        None if empty => "這個帳號尚無角色。",
        None => "",
    });
    STAGE.with_borrow_mut(|s| -> Result<(), JsValue> {
        s.looks
            .retain(|number, look| chars.iter().any(|c| c.number == *number && look.matches(c)));
        for c in &chars {
            s.looks.entry(c.number).or_insert_with(|| Look::new(c));
            s.load(atlas("face", c.face_image))?;
            s.load(motion_url(c.base_image).unwrap_or_else(|| atlas("body", c.base_image)))?;
        }
        s.page = s.page.min(pages(&chars).len() - 1);
        s.animation_start = js_sys::Date::now();
        s.roster = Some(chars);
        s.close_editor();
        s.selected = None;
        Ok(())
    })?;
    document()
        .get_element_by_id("login")
        .unwrap()
        .set_attribute("hidden", "")?;
    canvas().focus()?;
    status(result);
    Ok(())
}
pub(super) fn retry() {
    STAGE.with_borrow_mut(|s| s.pending = false);
    input("character-name").set_disabled(false);
}
pub(super) fn authenticated() -> bool {
    STAGE.with_borrow(|s| s.roster.is_some())
}

pub(super) fn awaiting_change() -> bool {
    STAGE.with_borrow(|s| s.pending)
}
fn activate(x: f64, y: f64) {
    enum Action {
        Submit,
        Back,
        Selected(String),
        Draw,
    }
    let action = STAGE.with_borrow_mut(|s| {
        if s.editor.is_some() {
            return Action::Selected(s.edit(x, y).into());
        }
        let Some(chars) = &s.roster else {
            return if LOGIN.contains(x, y) {
                Action::Submit
            } else {
                Action::Draw
            };
        };
        if BACK.contains(x, y) {
            return Action::Back;
        }
        let pages = pages(chars);
        if PREV.contains(x, y) && s.page > 0 {
            audio::effect(Cue::Select);
            s.page -= 1
        } else if NEXT.contains(x, y) && s.page + 1 < pages.len() {
            audio::effect(Cue::Select);
            s.page += 1
        } else {
            for col in 0..2 {
                let slot = pages[s.page] * 2 + col as u32;
                if let Some((i, c)) = chars.iter().enumerate().find(|(_, c)| c.slot == slot) {
                    let number = c.number;
                    let arrow = s
                        .looks
                        .get(&number)
                        .and_then(|look| look.arrows(col).find(|(rect, ..)| rect.contains(x, y)));
                    if let Some((_, _, part, forward)) = arrow {
                        let id = s
                            .looks
                            .get_mut(&number)
                            .expect("displayed character appearance")
                            .cycle(part, forward);
                        audio::effect(Cue::Select);
                        let url = match part {
                            Part::Face => atlas("face", id),
                            Part::Body => motion_url(id).unwrap_or_else(|| atlas("body", id)),
                        };
                        let _ = s.load(url);
                        return Action::Draw;
                    }
                    if delete_button(col).contains(x, y) {
                        audio::effect(Cue::Warning);
                        s.open(Editor::Delete {
                            slot,
                            number: c.number,
                            name: c.name.clone(),
                        });
                        return Action::Selected(String::new());
                    }
                    if select_button(col).contains(x, y) {
                        audio::effect(Cue::EnterCharacter);
                        s.selected = Some(i);
                        return Action::Selected(format!("已選取 {}", c.name));
                    }
                } else if slot < wire::CREATION_SLOTS && create_button(col).contains(x, y) {
                    audio::effect(Cue::Confirm);
                    s.open(Editor::new_character(slot));
                    return Action::Selected(String::new());
                }
            }
        }
        Action::Draw
    });
    match action {
        Action::Submit => input("submit").click(),
        Action::Back => {
            audio::effect(Cue::Back);
            super::logout();
        }
        Action::Selected(text) => status(&text),
        Action::Draw => redraw(),
    }
}
fn game_point(event: &MouseEvent) -> Option<(f64, f64)> {
    let bounds = canvas().get_bounding_client_rect();
    (bounds.width() > 0. && bounds.height() > 0.).then(|| {
        (
            (f64::from(event.client_x()) - bounds.left()) * WIDTH / bounds.width(),
            (f64::from(event.client_y()) - bounds.top()) * HEIGHT / bounds.height(),
        )
    })
}
pub(super) fn start() -> Result<(), JsValue> {
    let animate = Closure::<dyn Fn()>::new(|| {
        if !document().hidden()
            && STAGE.with_borrow(|s| match &s.editor {
                Some(Editor::Create(_, editor::Page::Appearance)) => true,
                None => s.roster.as_ref().is_some_and(|chars| !chars.is_empty()),
                _ => false,
            })
        {
            redraw();
        }
    });
    web_sys::window()
        .unwrap()
        .set_interval_with_callback_and_timeout_and_arguments_0(
            animate.as_ref().unchecked_ref(),
            50,
        )?;
    animate.forget();
    ACCOUNT.field("account")?;
    PASSWORD.field("password")?;
    STAGE.with_borrow_mut(|s| -> Result<(), JsValue> {
        for url in [
            "art/buttons.png",
            "art/login.png",
            "art/roster.png",
            "art/slot.png",
            "art/summary.png",
        ] {
            s.load(url.into())?
        }
        Ok(())
    })?;
    let hover = Closure::<dyn FnMut(MouseEvent)>::new(|event: MouseEvent| {
        let point = game_point(&event);
        STAGE.with_borrow_mut(|stage| stage.pointer = point);
        redraw();
    });
    canvas().add_event_listener_with_callback("mousemove", hover.as_ref().unchecked_ref())?;
    hover.forget();
    let leave = Closure::<dyn FnMut()>::new(|| {
        STAGE.with_borrow_mut(|stage| stage.pointer = None);
        redraw();
    });
    canvas().add_event_listener_with_callback("mouseleave", leave.as_ref().unchecked_ref())?;
    leave.forget();
    hold::listen()?;
    let reverse = Closure::<dyn FnMut(MouseEvent)>::new(|event: MouseEvent| {
        if let Some((x, y)) = game_point(&event) {
            if STAGE.with_borrow_mut(|s| s.rotate_preview(x, y, 1)) {
                event.prevent_default();
                redraw();
            }
        }
    });
    canvas().add_event_listener_with_callback("contextmenu", reverse.as_ref().unchecked_ref())?;
    reverse.forget();
    let click = Closure::<dyn FnMut(MouseEvent)>::new(|event: MouseEvent| {
        if event.detail() > 0 && STAGE.with_borrow(|s| s.consumed_press) {
            return;
        }
        if let Some((x, y)) = game_point(&event) {
            activate(x, y)
        }
    });
    canvas().add_event_listener_with_callback("click", click.as_ref().unchecked_ref())?;
    click.forget();
    let key = Closure::<dyn FnMut(KeyboardEvent)>::new(|e: KeyboardEvent| {
        if STAGE.with_borrow(|s| s.editor.is_some()) {
            if e.key() == "Escape" {
                e.prevent_default();
                STAGE.with_borrow_mut(Stage::back);
                status("");
            }
            return;
        }
        let rect = match e.key().as_str() {
            "1" | "ArrowLeft" => select_button(0),
            "2" | "ArrowRight" => select_button(1),
            "PageUp" => PREV,
            "PageDown" => NEXT,
            "Escape" => BACK,
            "Enter" => LOGIN,
            _ => return,
        };
        e.prevent_default();
        activate(rect.0 + 1., rect.1 + 1.);
    });
    canvas().add_event_listener_with_callback("keydown", key.as_ref().unchecked_ref())?;
    input("character-name")
        .add_event_listener_with_callback("keydown", key.as_ref().unchecked_ref())?;
    key.forget();
    let change = Closure::<dyn FnMut()>::new(redraw);
    for event in ["input", "keyup", "click", "compositionend"] {
        input("character-name")
            .add_event_listener_with_callback(event, change.as_ref().unchecked_ref())?;
    }
    change.forget();
    document()
        .query_selector("main")?
        .unwrap()
        .set_class_name("ready");
    login();
    Ok(())
}
