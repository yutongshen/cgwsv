use sha1::{Digest, Sha1};
use std::{collections::BTreeMap, env, error::Error, fs, path::Path};

// WAV sampler loop end is inclusive and expressed in original sample frames.
fn sampler_loop(wav: &[u8]) -> Option<[f64; 2]> {
    fn word(bytes: &[u8], offset: usize) -> Option<u32> {
        Some(u32::from_le_bytes(
            bytes.get(offset..offset + 4)?.try_into().ok()?,
        ))
    }
    let mut rate = 0;
    let mut points = None;
    let mut chunks = wav.get(12..)?;
    while chunks.len() >= 8 {
        let size = word(chunks, 4)? as usize;
        let data = chunks.get(8..8 + size)?;
        match &chunks[..4] {
            b"fmt " => rate = word(data, 4)?,
            b"smpl" if word(data, 28)? > 0 && word(data, 40)? == 0 => {
                points = Some([word(data, 44)?, word(data, 48)?.checked_add(1)?]);
            }
            _ => {}
        }
        chunks = chunks.get(8 + size + size % 2..).unwrap_or_default();
    }
    let [start, end] = points?;
    (start < end && rate > 0).then(|| {
        [
            f64::from(start) / f64::from(rate),
            f64::from(end) / f64::from(rate),
        ]
    })
}

fn main() -> Result<(), Box<dyn Error>> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    let [source, destination] = args.as_slice() else {
        return Err("usage: asset-tool CROSSGATE_BIN AUDIO_OUTPUT".into());
    };
    let source = Path::new(source);
    let destination = Path::new(destination);
    fs::create_dir_all(destination)?;
    let mut loops = BTreeMap::new();
    let mut catalog = BTreeMap::new();
    for group in ["bgm", "se"] {
        for file in fs::read_dir(source.join(group))? {
            let file = file?.path();
            let name = file
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or("invalid asset name")?
                .to_ascii_lowercase();
            if !name.ends_with(".wav") {
                continue;
            }
            let data = fs::read(&file)?;
            if data.get(..4) != Some(b"RIFF") || data.get(8..12) != Some(b"WAVE") {
                return Err(format!("invalid WAV: {name}").into());
            }
            let url = format!(
                "{}.{:x}.wav",
                name.trim_end_matches(".wav"),
                Sha1::digest(&data)
            );
            if group == "bgm" {
                if let Some(points) = sampler_loop(&data) {
                    loops.insert(name.clone(), points);
                }
            }
            let path = destination.join(&url);
            if !path.exists() {
                fs::write(path, data)?;
            }
            if catalog
                .insert(format!("{group}/{name}"), format!("audio/{url}"))
                .is_some()
            {
                return Err(format!("duplicate asset: {name}").into());
            }
        }
    }
    // The client config also contains stop commands and aliases. Preserve those verbatim.
    let config = fs::read_to_string(source.join("bgm/bgm.cf"))?;
    let mut tracks = BTreeMap::new();
    for line in config.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        if fields.is_empty() || fields[0].starts_with('#') || fields[0] == "-1" {
            continue;
        }
        let [slot, _, file, volume, mode, _] = fields.as_slice() else {
            return Err("invalid BGM row".into());
        };
        let name = file
            .rsplit('\\')
            .next()
            .ok_or("missing BGM filename")?
            .to_ascii_lowercase();
        let url = catalog
            .get(&format!("bgm/{name}"))
            .ok_or_else(|| format!("missing BGM {name}"))?;
        tracks.insert(
            *slot,
            serde_json::json!({"url":url,"volume":volume.parse::<u8>()?,"loop":*mode=="2","loopPoints":loops.get(&name)}),
        );
    }
    for slot in ["17", "42"] {
        if !tracks.contains_key(slot) {
            return Err(format!("missing menu BGM {slot}").into());
        }
    }
    for name in ["00", "02", "03", "04", "08", "25"] {
        if !catalog.contains_key(&format!("se/cgsys{name}.wav")) {
            return Err(format!("missing menu sound {name}").into());
        }
    }
    let index = serde_json::json!({"files":catalog,"tracks":tracks});
    fs::write(destination.join("index.json"), serde_json::to_vec(&index)?)?;
    fs::write(destination.join("bgm.cf"), config)?;
    Ok(())
}
