use serde::{Deserialize, Serialize};

pub const CREATION_SLOTS: u32 = 2;

#[derive(Serialize, Deserialize)]
pub struct Login {
    pub account: String,
    pub password: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Character {
    pub slot: u32,
    pub number: u64,
    pub name: String,
    pub face_image: u32,
    pub base_image: u32,
    pub level: i64,
    pub job: String,
    pub abilities: [i64; 5],
    pub elements: [i64; 4],
    pub login_count: i64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Creation {
    pub slot: u32,
    pub name: String,
    #[serde(rename = "gallery_index")]
    pub model: u8,
    pub color: u8,
    #[serde(default)]
    pub eyes: u8,
    #[serde(default)]
    pub mouth: u8,
    pub abilities: [u8; 5],
    pub elements: [u8; 4],
}

impl Creation {
    pub const MODELS: u8 = 42;

    pub fn gallery_portrait(model: u8) -> Option<u32> {
        if model >= Self::MODELS {
            return None;
        }
        let index = usize::from(model % 14);
        Some(match model / 14 {
            0 => 240000 + index as u32 * 100,
            1 => 241400 + index as u32 * 100,
            _ => [
                205000, 205100, 205200, 205300, 205400, 205500, 270000, 205700, 205800, 205900,
                270100, 206100, 206200, 206300,
            ][index],
        })
    }

    pub fn preview_bodies(&self) -> Option<[u32; 2]> {
        if self.color >= 4 || self.model >= Self::MODELS {
            return None;
        }
        let index = u32::from(self.model % 14);
        let offset = (index + if index >= 7 { 3 } else { 0 }) * 25;
        let pair = match self.model / 14 {
            0 => [100002 + offset, 105002 + offset],
            1 => [106002 + offset; 2],
            _ => {
                let base = match index {
                    0..=5 => [105502, 105527, 104402, 104432, 104462, 104492][index as usize],
                    6 => 120102,
                    10 => 120126,
                    _ => return None,
                };
                [base; 2]
            }
        };
        Some(pair.map(|id| id + 6 * u32::from(self.color)))
    }

    pub fn images(&self) -> Option<(u32, u32)> {
        if self.eyes >= 5 || self.mouth >= 5 {
            return None;
        }
        let [_, body] = self.preview_bodies()?;
        let face = Self::gallery_portrait(self.model)?
            + u32::from(self.color) * 25
            + u32::from(self.eyes) * 5
            + u32::from(self.mouth);
        Some((body, face))
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.name.trim().is_empty()
            || self.name.trim() != self.name
            || self.name.chars().any(char::is_control)
            || self.name.chars().count() > 16
        {
            return Err("名稱請輸入 1 至 16 個字，首尾不能有空白。");
        }
        if self.images().is_none() {
            return Err("請選擇有效的外觀與配色。");
        }
        if self.abilities.iter().any(|&v| v > 15)
            || self.abilities.map(u16::from).iter().sum::<u16>() != 30
        {
            return Err("能力值共 30 點，每項最多 15 點。");
        }
        let [earth, water, fire, wind] = self.elements;
        if self.elements.map(u16::from).iter().sum::<u16>() != 10
            || (earth > 0 && fire > 0)
            || (water > 0 && wind > 0)
        {
            return Err("屬性共 10 點，只能分配給單一或相鄰屬性。");
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
pub enum RosterCommand {
    Create(Creation),
    Delete { slot: u32, number: u64 },
}

#[derive(Serialize, Deserialize)]
pub enum Event {
    Characters(Vec<Character>),
    Error(String),
}

#[cfg(test)]
mod gallery_tests {
    use super::Creation;

    #[test]
    fn native_gallery_matches_preview_and_creation_ids() {
        let mut draft = Creation {
            slot: 0,
            name: String::new(),
            model: 0,
            color: 2,
            eyes: 3,
            mouth: 4,
            abilities: [0; 5],
            elements: [0; 4],
        };
        for (model, bodies, face) in [
            (0, [100014, 105014], 240069),
            (14, [106014, 106014], 241469),
            (34, [120114, 120114], 270069),
            (38, [120138, 120138], 270169),
        ] {
            draft.model = model;
            assert_eq!(draft.preview_bodies(), Some(bodies));
            assert_eq!(draft.images(), Some((bodies[1], face)));
        }
        for model in [35, 36, 37, 39, 40, 41] {
            draft.model = model;
            assert!(Creation::gallery_portrait(model).is_some());
            assert!(draft.images().is_none());
        }
    }
}
