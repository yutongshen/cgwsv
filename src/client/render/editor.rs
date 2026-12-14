use super::{atlas, canvas, fill, ink, input, Button, Context, Rect, Stage};
use crate::audio::{effect, Cue};
use wire::{Creation, RosterCommand};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Page {
    Appearance,
    Allocation,
}

pub(super) enum Editor {
    Create(Creation, Page),
    Delete {
        slot: u32,
        number: u64,
        name: String,
    },
}

const NAME: Rect = Rect(390., 105., 98., 18.);
const ART: &str = "art/creation/";
const FORMS: u8 = 14;

#[derive(Clone, Copy)]
enum Change {
    Gallery,
    Color,
    Eye,
    Mouth,
    Ability(usize),
    Element(usize),
}
#[derive(Clone, Copy)]
enum Action {
    Pick(u8),
    Change(Change, i8),
    Back,
    Accept,
}

#[derive(Clone, Copy)]
enum Image {
    Back,
    Frame,
    Control(u8),
}
#[derive(Clone, Copy)]
struct Target {
    area: Rect,
    action: Action,
    image: Image,
}

fn control(x: f64, y: f64, row: u8, action: Action) -> Target {
    let (w, h) = match row {
        0 => (68., 17.),
        1 | 2 => (52., 17.),
        3 | 4 => (20., 18.),
        _ => (12., 11.),
    };
    Target {
        area: Rect(x, y, w, h),
        action,
        image: Image::Control(row),
    }
}

fn back(x: f64, y: f64) -> Target {
    Target {
        area: Rect(x, y, 68., 17.),
        action: Action::Back,
        image: Image::Back,
    }
}

fn gallery_cell(index: u8) -> Rect {
    let (x, y) = match index {
        0..=2 => (79., 133. + 74. * f64::from(index)),
        3..=6 => (147., 97. + 74. * f64::from(index - 3)),
        7..=9 => (283., 133. + 74. * f64::from(index - 7)),
        _ => (215., 97. + 74. * f64::from(index - 10)),
    };
    Rect(x, y, 64., 72.)
}

fn pair(x: f64, y: f64, gap: f64, row: u8, change: Change) -> [Target; 2] {
    [
        control(x, y, row, Action::Change(change, -1)),
        control(x + gap, y, row + 1, Action::Change(change, 1)),
    ]
}

impl Editor {
    pub(super) fn new_character(slot: u32) -> Self {
        Self::Create(
            Creation {
                slot,
                name: String::new(),
                model: 14,
                color: 0,
                eyes: 0,
                mouth: 0,
                abilities: [0; 5],
                elements: [0; 4],
            },
            Page::Appearance,
        )
    }

    fn targets(&self) -> Vec<Target> {
        let mut items = Vec::new();
        match self {
            Self::Create(draft, Page::Appearance) => {
                for i in 0..FORMS {
                    items.push(Target {
                        area: gallery_cell(i),
                        action: Action::Pick(draft.model / FORMS * FORMS + i),
                        image: Image::Frame,
                    });
                }
                items.extend(pair(186., 420., 36., 3, Change::Gallery));
                items.extend(pair(458., 268., 101., 3, Change::Color));
                items.extend([back(105., 400.), control(256., 400., 0, Action::Accept)]);
            }
            Self::Create(_, Page::Allocation) => {
                items.extend(pair(428., 130., 32., 5, Change::Eye));
                items.extend(pair(428., 148., 32., 5, Change::Mouth));
                for i in 0..5 {
                    items.extend(pair(
                        504.,
                        199. + 14. * i as f64,
                        14.,
                        5,
                        Change::Ability(i),
                    ));
                }
                for i in 0..4 {
                    items.extend(pair(
                        546.,
                        307. + 14. * i as f64,
                        14.,
                        5,
                        Change::Element(i),
                    ));
                }
                items.extend([back(371., 372.), control(450., 372., 0, Action::Accept)]);
            }
            Self::Delete { .. } => items.extend([
                control(247., 268., 1, Action::Accept),
                control(341., 268., 2, Action::Back),
            ]),
        }
        items
    }

    pub(super) fn paint(&self, stage: &Stage, ctx: &Context) {
        match self {
            Self::Create(draft, Page::Appearance) => {
                stage.picture(ctx, "art/creation/appearance.png", 0., 0.);
                stage.picture(ctx, "art/creation/gallery.png", 25., 56.);
                stage.picture(ctx, "art/creation/preview.png", 439., 117.);
                for i in 0..FORMS {
                    let model = draft.model / FORMS * FORMS + i;
                    if let Some(id) = Creation::gallery_portrait(model) {
                        stage.sprite(ctx, "face", id, gallery_cell(i));
                    }
                }
                let page = draft.model / FORMS + 1;
                stage.picture(
                    ctx,
                    &format!("{ART}page{page}.png"),
                    if page == 3 { 197. } else { 199. },
                    406.,
                );
                stage.picture(ctx, "art/creation/page3.png", 215., 406.);
                if let Some(bodies) = draft.preview_bodies() {
                    for (body, y) in bodies.into_iter().zip([243., 396.]) {
                        stage.motion(ctx, body, 517., y, true);
                    }
                }
            }
            Self::Create(draft, Page::Allocation) => {
                stage.picture(ctx, "art/creation/allocation.png", 0., 0.);
                stage.picture(ctx, "art/creation/sheet.png", 328., 60.);
                if let Some((_, face)) = draft.images() {
                    stage.sprite(ctx, "face", face, Rect(505., 88., 64., 72.));
                }
                let field = input("character-name");
                ctx.save();
                ctx.begin_path();
                ctx.rect(NAME.0, NAME.1, NAME.2, NAME.3);
                ctx.clip();
                let name = field.value();
                ink(ctx, &name, NAME.0 + 1., NAME.1 + 14., NAME.2 - 3.);
                if super::document()
                    .active_element()
                    .is_some_and(|el| el.id() == "character-name")
                {
                    let end = field.selection_end().ok().flatten().unwrap_or(0) as usize;
                    let prefix = String::from_utf16_lossy(
                        &name.encode_utf16().take(end).collect::<Vec<_>>(),
                    );
                    let width = ctx.measure_text(&prefix).map_or(0., |m| m.width());
                    let total = ctx.measure_text(&name).map_or(1., |m| m.width().max(1.));
                    fill(
                        ctx,
                        Rect(
                            NAME.0 + 1. + width * ((NAME.2 - 3.) / total).min(1.),
                            NAME.1 + 2.,
                            1.,
                            13.,
                        ),
                        "#443039",
                    );
                }
                ctx.restore();
                ink(
                    ctx,
                    &(30 - draft.abilities.iter().sum::<u8>()).to_string(),
                    488.,
                    195.,
                    28.,
                );
                for (i, n) in draft.abilities.iter().enumerate() {
                    ink(ctx, &n.to_string(), 480., 209. + 14. * i as f64, 22.);
                }
                ink(
                    ctx,
                    &(10 - draft.elements.iter().sum::<u8>()).to_string(),
                    488.,
                    290.,
                    28.,
                );
                for (i, (value, kind)) in draft
                    .elements
                    .iter()
                    .zip(["earth", "water", "fire", "wind"])
                    .enumerate()
                {
                    for j in 0..*value {
                        stage.picture(
                            ctx,
                            &format!("{ART}{kind}.png"),
                            441. + 10. * f64::from(j),
                            306. + 14. * i as f64,
                        );
                    }
                }
            }
            Self::Delete { name, .. } => {
                stage.picture(ctx, "art/creation/dialog.png", 130., 156.);
                ctx.set_font("bold 16px MingLiU, serif");
                ctx.set_fill_style_str("#ffffff");
                ctx.set_text_align("center");
                let _ = ctx.fill_text_with_max_width(
                    &format!("確定要刪除「{name}」嗎？"),
                    320.,
                    222.,
                    346.,
                );
                let _ = ctx.fill_text("角色刪除後無法復原。", 320., 247.);
                ctx.set_text_align("start");
            }
        }
        for target in self.targets() {
            let rect = target.area;
            let hovered = stage.pointer.is_some_and(|(x, y)| rect.contains(x, y));
            let enabled = !stage.pending && self.allowed(target.action).is_ok();
            match target.image {
                Image::Back => stage.button(ctx, rect, Button::Back, enabled, false),
                Image::Frame => {
                    if matches!((self,target.action),(Self::Create(d,_),Action::Pick(m)) if d.model==m)
                        || hovered
                    {
                        stage.picture(ctx, "art/creation/selected.png", rect.0, rect.1 - 1.);
                    }
                }
                Image::Control(row) => {
                    if let Some(img) = stage
                        .images
                        .get("art/creation/controls.png")
                        .filter(|img| img.natural_width() > 0)
                    {
                        let column = if !enabled {
                            1.
                        } else if hovered {
                            2.
                        } else {
                            0.
                        };
                        let offset = if stage.held.as_ref().is_some_and(|h| h.area == Some(rect)) {
                            1.
                        } else {
                            0.
                        };
                        let _=ctx.draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(img,column*68.,f64::from(row)*18.,rect.2,rect.3,rect.0,rect.1+offset,rect.2,rect.3);
                    }
                }
            }
        }
    }

    pub(super) fn points_button(&self, x: f64, y: f64) -> Option<(Rect, bool)> {
        let target = self.targets().into_iter().find(|t| t.area.contains(x, y))?;
        match target.action {
            Action::Change(Change::Ability(_) | Change::Element(_), _) => {
                Some((target.area, self.allowed(target.action).is_ok()))
            }
            _ => None,
        }
    }

    fn allowed(&self, action: Action) -> Result<(), &'static str> {
        let (Self::Create(d, _), Action::Change(what, delta)) = (self, action) else {
            return Ok(());
        };
        let (values, i, limit, budget): (&[u8], usize, u8, u8) = match what {
            Change::Ability(i) => (&d.abilities, i, 15, 30),
            Change::Element(i) => (&d.elements, i, 10, 10),
            _ => return Ok(()),
        };
        if delta < 0 && values[i] == 0 {
            return Err("這項已是 0 點。");
        }
        if delta > 0 && values[i] >= limit {
            return Err("這項已達配點上限。");
        }
        if let Change::Element(index) = what {
            if delta > 0 && d.elements[(index + 2) % 4] > 0 {
                return Err("????????????");
            }
        } else if delta > 0 && values.iter().sum::<u8>() >= budget {
            return Err("????????????????");
        }
        Ok(())
    }

    fn request(&self) -> Result<RosterCommand, &'static str> {
        match self {
            Self::Create(draft, _) => {
                draft.validate()?;
                Ok(RosterCommand::Create(draft.clone()))
            }
            Self::Delete { slot, number, .. } => Ok(RosterCommand::Delete {
                slot: *slot,
                number: *number,
            }),
        }
    }
}

fn step(value: u8, delta: i8, count: u8) -> u8 {
    (i16::from(value) + i16::from(delta)).rem_euclid(i16::from(count)) as u8
}

impl Stage {
    pub(super) fn close_editor(&mut self) {
        self.stop_hold();
        self.images.retain(|url, _| !url.starts_with("art/turn/"));
        self.editor = None;
        self.pending = false;
        let field = input("character-name");
        field.set_hidden(true);
        field.set_value("");
    }

    fn preview(&mut self) {
        let Some(Editor::Create(draft, page)) = &self.editor else {
            return;
        };
        let mut urls = Vec::new();
        if let Some((_, face)) = draft.images() {
            urls.push(atlas("face", face));
        }
        if *page == Page::Appearance {
            for id in draft.preview_bodies().into_iter().flatten() {
                urls.extend(super::facing_url(id, self.preview_direction));
            }
            for i in 0..FORMS {
                if let Some(face) = Creation::gallery_portrait(draft.model / FORMS * FORMS + i) {
                    urls.push(atlas("face", face));
                }
            }
        }
        self.images
            .retain(|url, _| !url.starts_with("art/turn/") || urls.contains(url));
        for url in urls {
            let _ = self.load(url);
        }
    }

    pub(super) fn open(&mut self, editor: Editor) {
        self.close_editor();
        let files: &[&str] = match &editor {
            Editor::Delete { .. } => &["dialog", "controls"],
            Editor::Create(..) => &[
                "appearance",
                "allocation",
                "gallery",
                "page1",
                "page2",
                "page3",
                "preview",
                "selected",
                "sheet",
                "controls",
                "earth",
                "water",
                "fire",
                "wind",
            ],
        };
        for file in files {
            let _ = self.load(format!("{ART}{file}.png"));
        }
        self.preview_direction = 5;
        self.animation_start = js_sys::Date::now();
        self.editor = Some(editor);
        self.preview();
    }

    pub(super) fn back(&mut self) {
        self.stop_hold();
        if self.pending {
            return;
        }
        effect(if matches!(self.editor, Some(Editor::Delete { .. })) {
            Cue::Dialog
        } else {
            Cue::Back
        });
        if let Some(Editor::Create(draft, page @ Page::Allocation)) = &mut self.editor {
            draft.name = input("character-name").value();
            *page = Page::Appearance;
            input("character-name").set_hidden(true);
        } else {
            self.close_editor();
        }
        let _ = canvas().focus();
    }

    pub(super) fn rotate_preview(&mut self, x: f64, y: f64, delta: i8) -> bool {
        if !matches!(self.editor, Some(Editor::Create(_, Page::Appearance)))
            || ![138., 291.]
                .into_iter()
                .any(|top| Rect(455., top, 125., 125.).contains(x, y))
        {
            return false;
        }
        self.preview_direction = step(self.preview_direction, delta, 8);
        self.preview();
        true
    }

    pub(super) fn edit(&mut self, x: f64, y: f64) -> &'static str {
        if self.pending {
            return "等待遊戲伺服器回覆…";
        }
        if self.rotate_preview(x, y, -1) {
            return "";
        }
        let Some(editor) = &mut self.editor else {
            return "";
        };
        let Some(target) = editor.targets().into_iter().find(|t| t.area.contains(x, y)) else {
            return "";
        };
        if let Err(reason) = editor.allowed(target.action) {
            return reason;
        }
        match target.action {
            Action::Back => self.back(),
            Action::Accept => {
                match editor {
                    Editor::Create(draft, page @ Page::Appearance) => {
                        effect(Cue::Confirm);
                        *page = Page::Allocation;
                        let field = input("character-name");
                        let _ = NAME.field("character-name");
                        field.set_value(&draft.name);
                        field.set_hidden(false);
                        field.set_disabled(false);
                        return "";
                    }
                    Editor::Create(draft, Page::Allocation) => {
                        draft.name = input("character-name").value()
                    }
                    Editor::Delete { .. } => {}
                }
                let cmd = match editor.request() {
                    Ok(cmd) => cmd,
                    Err(reason) => {
                        effect(Cue::Warning);
                        return reason;
                    }
                };
                if !crate::command(cmd) {
                    return "連線已中斷，請重新登入。";
                }
                effect(if matches!(editor, Editor::Delete { .. }) {
                    Cue::Dialog
                } else {
                    Cue::Confirm
                });
                self.pending = true;
                input("character-name").set_disabled(true);
                return "等待遊戲伺服器回覆…";
            }
            Action::Pick(model) => {
                if let Editor::Create(d, _) = editor {
                    let old = d.model;
                    d.model = model;
                    if d.preview_bodies().is_some() {
                        d.color = 0;
                    } else {
                        d.model = old;
                    }
                }
            }
            Action::Change(what, delta) => {
                if !matches!(what, Change::Gallery | Change::Color) {
                    effect(Cue::Select);
                }
                if let Editor::Create(d, _) = editor {
                    match what {
                        Change::Gallery => {
                            let page = (d.model / FORMS).saturating_add_signed(delta).min(2);
                            d.model = page * FORMS + d.model % FORMS;
                            if d.preview_bodies().is_none() {
                                d.model = page * FORMS;
                            }
                        }
                        Change::Color => d.color = step(d.color, delta, 4),
                        Change::Eye => d.eyes = step(d.eyes, delta, 5),
                        Change::Mouth => d.mouth = step(d.mouth, delta, 5),
                        Change::Ability(i) => {
                            d.abilities[i] = d.abilities[i].saturating_add_signed(delta)
                        }
                        Change::Element(i) => {
                            if delta > 0 && d.elements.iter().sum::<u8>() == 10 {
                                if let Some(donor) = d
                                    .elements
                                    .iter()
                                    .enumerate()
                                    .position(|(index, &points)| index != i && points > 0)
                                {
                                    d.elements[donor] -= 1;
                                }
                            }
                            d.elements[i] = d.elements[i].saturating_add_signed(delta)
                        }
                    }
                }
            }
        }
        self.preview();
        ""
    }
}
