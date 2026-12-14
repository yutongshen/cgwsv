use super::{card, Button, Rect};
use wire::{Character, Creation};

#[derive(Clone, Copy)]
pub(super) enum Part {
    Face,
    Body,
}

pub(super) struct Versions {
    ids: Vec<u32>,
    selected: usize,
}

impl Versions {
    fn new(original: u32, ids: Vec<u32>) -> Self {
        match ids.iter().position(|&id| id == original) {
            Some(selected) => Self { ids, selected },
            None => Self {
                ids: vec![original],
                selected: 0,
            },
        }
    }
    pub(super) fn current(&self) -> u32 {
        self.ids[self.selected]
    }
    pub(super) fn cycle(&mut self, forward: bool) -> u32 {
        let count = self.ids.len();
        self.selected = (self.selected + if forward { 1 } else { count - 1 }) % count;
        self.current()
    }
}

pub(super) struct Look {
    source: (u32, u32),
    face: Versions,
    body: Versions,
}

impl Look {
    pub(super) fn new(ch: &Character) -> Self {
        Self {
            source: (ch.face_image, ch.base_image),
            face: face_versions(ch.face_image),
            body: body_versions(ch.base_image),
        }
    }
    pub(super) fn matches(&self, ch: &Character) -> bool {
        self.source == (ch.face_image, ch.base_image)
    }
    pub(super) fn part(&self, p: Part) -> &Versions {
        match p {
            Part::Face => &self.face,
            Part::Body => &self.body,
        }
    }
    pub(super) fn cycle(&mut self, p: Part, forward: bool) -> u32 {
        match p {
            Part::Face => self.face.cycle(forward),
            Part::Body => self.body.cycle(forward),
        }
    }
    pub(super) fn arrows(
        &self,
        col: usize,
    ) -> impl Iterator<Item = (Rect, Button, Part, bool)> + '_ {
        let x = card(col).0;
        [
            (Part::Face, 159., 237., 140.),
            // The body controls sit in the tabs along the preview's top border.
            (Part::Body, 54., 239., 205.),
        ]
        .into_iter()
        .filter(|(part, ..)| self.part(*part).ids.len() > 1)
        .flat_map(move |(part, left, right, y)| {
            [
                (Rect(x + left, y, 12., 13.), Button::Prev, part, false),
                (Rect(x + right, y, 12., 13.), Button::Next, part, true),
            ]
        })
    }
}

fn face_versions(id: u32) -> Versions {
    // The original portraits use decimal positions for colour, eyes and mouth.
    // Later portrait sets pack each colour into 25 consecutive frames.
    const EXPANSION: [u32; 14] = [
        200000, 200200, 200800, 201000, 201200, 201400, 201600, 200400, 200600, 201800, 202000,
        202200, 202400, 202600,
    ];
    for (index, expansion) in EXPANSION.into_iter().enumerate() {
        let classic = [
            30000, 34000, 38000, 46000, 42000, 50000, 54000, 70000, 74000, 78000, 82000, 86000,
            90000, 94000,
        ][index];
        let second = 202800 + index as u32 * 100;
        let third = 240000 + index as u32 * 100;
        let classic_offset = id
            .checked_sub(classic)
            .filter(|n| *n < 4000 && n % 1000 / 10 < 5 && n % 10 < 5)
            .map(|n| n / 1000 * 25 + n % 1000 / 10 * 5 + n % 10);
        let packed = |base| id.checked_sub(base).filter(|n| *n < 100);
        if let Some(n) = classic_offset
            .or_else(|| packed(second))
            .or_else(|| packed(third))
        {
            return Versions::new(
                id,
                vec![
                    classic + n / 25 * 1000 + n % 25 / 5 * 10 + n % 5,
                    second + n,
                    third + n,
                ],
            );
        }
        let newer =
            Creation::gallery_portrait(14 + index as u8).expect("fourteen expansion models");
        if let Some(n) = packed(expansion).or_else(|| packed(newer)) {
            return Versions::new(id, vec![expansion + n, newer + n]);
        }
    }
    Versions::new(id, vec![id])
}

fn body_versions(id: u32) -> Versions {
    for base in [100000, 105000] {
        if let Some(offset) = id.checked_sub(base) {
            if matches!(offset/25,0..=6|10..=16) && offset % 25 < 24 {
                return Versions::new(id, vec![100000 + offset, 105000 + offset]);
            }
        }
    }
    Versions::new(id, vec![id])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cycles_keep_colour_eyes_mouth_and_body_pose() {
        let mut face = face_versions(43021);
        assert_eq!(face.cycle(true), 203236);
        assert_eq!(face.cycle(true), 240436);
        assert_eq!(face.cycle(true), 43021);
        assert_eq!(body_versions(105033).cycle(true), 100033);
    }
    #[test]
    fn newer_bodies_and_unknown_graphics_keep_their_own_image() {
        assert_eq!(body_versions(106252).ids, vec![106252]);
        assert_eq!(face_versions(242225).cycle(false), 200625);
        assert_eq!(face_versions(999999).ids, vec![999999]);
    }
}
