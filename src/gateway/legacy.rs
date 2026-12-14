use std::io::{self, ErrorKind};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use wire::{Character, Event, Login, RosterCommand};

pub(super) struct Game(BufReader<TcpStream>);

fn invalid() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "遊戲伺服器回覆格式異常")
}

impl Game {
    pub(super) async fn connect(address: &str) -> io::Result<Self> {
        let mut game = Self(BufReader::new(TcpStream::connect(address).await?));
        game.send("cgws 1 UTF8\n").await?;
        if game.line().await? != "cgrs 1 UTF8" {
            return Err(invalid());
        }
        game.send("Or cgwsv\n").await?;
        if game.line().await? != "LOh cgwsv" {
            return Err(invalid());
        }
        Ok(game)
    }

    async fn send(&mut self, line: &str) -> io::Result<()> {
        self.0.get_mut().write_all(line.as_bytes()).await
    }

    pub(super) async fn line(&mut self) -> io::Result<String> {
        let mut bytes = Vec::new();
        (&mut self.0)
            .take(65536)
            .read_until(b'\n', &mut bytes)
            .await?;
        if bytes.pop() != Some(b'\n') {
            return Err(invalid());
        }
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
        String::from_utf8(bytes).map_err(|_| invalid())
    }

    pub(super) async fn login(&mut self, login: Login) -> io::Result<Vec<Character>> {
        let account = field(&login.account)?;
        let password = field(&login.password)?;
        self.send(&format!("JFVf web {password} {account} web\n"))
            .await?;
        let reply = self.line().await?;
        match reply
            .split([' ', '\x17'])
            .take(2)
            .collect::<Vec<_>>()
            .as_slice()
        {
            ["whV", "0"] => {}
            ["whV", "3"] => {
                return Err(io::Error::new(
                    ErrorKind::PermissionDenied,
                    "帳號或密碼錯誤，或帳號已停用",
                ))
            }
            ["whV", _] => {
                return Err(io::Error::new(
                    ErrorKind::PermissionDenied,
                    "帳號目前無法登入",
                ))
            }
            _ => return Err(invalid()),
        }
        self.characters().await
    }

    async fn characters(&mut self) -> io::Result<Vec<Character>> {
        self.send("Gp\n").await?;
        let mut reply = self.line().await?;
        if reply.split([' ', '\x17']).next() == Some("PfM") {
            reply = self.line().await?;
        }
        let mut fields = reply.splitn(3, [' ', '\x17']);
        if fields.next() != Some("Daj") || fields.next() != Some("0") {
            return Err(invalid());
        }
        roster(fields.next().ok_or_else(invalid)?)
    }

    pub(super) async fn change(
        &mut self,
        command: RosterCommand,
        roster: &mut Vec<Character>,
    ) -> io::Result<Event> {
        match command {
            RosterCommand::Create(draft) => {
                if let Err(reason) = draft.validate() {
                    return Ok(Event::Error(reason.into()));
                }
                if draft.slot >= wire::CREATION_SLOTS || roster.iter().any(|c| c.slot == draft.slot)
                {
                    return Ok(Event::Error("這個欄位無法建立角色。".into()));
                }
                let (body, face) = draft.images().ok_or_else(invalid)?;
                let attributes = draft
                    .abilities
                    .into_iter()
                    .chain(draft.elements)
                    .map(|v| base62(v.into()))
                    .collect::<Vec<_>>()
                    .join(" ");
                self.send(&format!(
                    "aSEl {} {} {} {} {attributes}\n",
                    base62(draft.slot.into()),
                    field(&draft.name)?,
                    base62(body.into()),
                    base62(face.into())
                ))
                .await?;
                let reply = self.line().await?;
                match reply.split([' ', '\x17']).collect::<Vec<_>>().as_slice() {
                    ["DZ", "successful", id, ..] => {
                        let updated = self.characters().await?;
                        if !updated.iter().any(|c| {
                            c.slot == draft.slot && base62(c.number) == *id && c.name == draft.name
                        }) {
                            return Err(invalid());
                        }
                        *roster = updated;
                    }
                    ["DZ", "failed", _, "DuplicateCharName", ..] => {
                        return Ok(Event::Error("這個角色名稱已有人使用。".into()))
                    }
                    ["DZ", "failed", ..] => {
                        return Ok(Event::Error("遊戲伺服器拒絕建立角色。".into()))
                    }
                    _ => return Err(invalid()),
                }
            }
            RosterCommand::Delete { slot, number } => {
                if !roster.iter().any(|c| c.slot == slot && c.number == number) {
                    return Ok(Event::Error("角色清單已變更，請重新登入確認。".into()));
                }
                self.send(&format!("Godf {}\n", base62(number))).await?;
                let reply = self.line().await?;
                match reply.split([' ', '\x17']).collect::<Vec<_>>().as_slice() {
                    ["oy", "successful", ..] => roster.retain(|c| c.number != number),
                    ["oy", "failed", ..] => {
                        return Ok(Event::Error("遊戲伺服器拒絕刪除，角色仍保留。".into()))
                    }
                    _ => return Err(invalid()),
                }
            }
        }
        Ok(Event::Characters(roster.clone()))
    }
}

fn base62(mut value: u64) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut digits = Vec::new();
    loop {
        digits.push(DIGITS[(value % 62) as usize] as char);
        value /= 62;
        if value == 0 {
            return digits.into_iter().rev().collect();
        }
    }
}

fn field(value: &str) -> io::Result<String> {
    if value.is_empty() || value.len() > 1024 || value.chars().any(char::is_control) {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "請檢查帳號與密碼格式",
        ));
    }
    Ok(value.replace('\\', "\\\\").replace(' ', "\\S"))
}

fn unescape(value: &str, alphabet: &[(char, char)]) -> String {
    let mut output = String::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some((_, replacement)) =
                alphabet.iter().find(|(code, _)| Some(code) == chars.peek())
            {
                output.push(*replacement);
                chars.next();
                continue;
            }
        }
        output.push(c);
    }
    output
}

fn roster(data: &str) -> io::Result<Vec<Character>> {
    let sheet = unescape(data, &[('\\', '\\'), ('S', ' '), ('n', '\n'), ('r', '\r')]);
    let cell = |s: &str| unescape(s, &[('y', '\\'), ('z', '|'), ('c', ','), ('n', '\n')]);
    let mut columns = sheet.split('|');
    let mut characters = Vec::new();
    while let Some(name) = columns.next() {
        if name.is_empty() && columns.clone().next().is_none() {
            break;
        }
        let details = cell(columns.next().ok_or_else(invalid)?);
        let fields: Vec<_> = details.split('|').collect();
        if fields.len() != 19 {
            return Err(invalid());
        }
        let number = |i: usize| fields[i].parse::<i64>().map_err(|_| invalid());
        characters.push(Character {
            slot: fields[0].parse().map_err(|_| invalid())?,
            number: fields[14].parse().map_err(|_| invalid())?,
            name: cell(name),
            face_image: fields[1].parse().map_err(|_| invalid())?,
            base_image: fields[17].parse().map_err(|_| invalid())?,
            level: number(2)?,
            abilities: [number(3)?, number(4)?, number(5)?, number(6)?, number(7)?],
            elements: [number(8)?, number(9)?, number(10)?, number(11)?],
            login_count: number(12)?,
            job: cell(fields[15]),
        });
    }
    Ok(characters)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn deletion_checks_identity_and_waits_for_upstream_success() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (upstream, _) = listener.accept().await.unwrap();
        let mut game = Game(BufReader::new(client));
        let mut characters = roster(r"測試|1\\z241400\\z1\\z0\\z0\\z0\\z0\\z0\\z0\\z0\\z0\\z0\\z0\\z測試\\z62\\z遊民\\z0\\z106002\\z0|").unwrap();
        let reject = game
            .change(
                RosterCommand::Delete {
                    slot: 0,
                    number: 62,
                },
                &mut characters,
            )
            .await
            .unwrap();
        assert!(matches!(reject, Event::Error(_)));
        let peer = tokio::spawn(async move {
            let mut server = Game(BufReader::new(upstream));
            for result in ["oy failed delete\\Sfailed\n", "oy successful \n"] {
                assert_eq!(server.line().await.unwrap(), "Godf 10");
                server.send(result).await.unwrap();
            }
        });
        let delete = || RosterCommand::Delete {
            slot: 1,
            number: 62,
        };
        assert!(matches!(
            game.change(delete(), &mut characters).await.unwrap(),
            Event::Error(_)
        ));
        assert_eq!(characters.len(), 1);
        assert!(
            matches!(game.change(delete(), &mut characters).await.unwrap(),Event::Characters(rows) if rows.is_empty())
        );
        peer.await.unwrap();
    }

    #[test]
    fn roster_decodes_nested_cells_and_packet_escapes() {
        let data = r"勇者\S\\z一|0\\z0\\z12\\z0\\z0\\z0\\z0\\z0\\z0\\z0\\z0\\z0\\z0\\z勇者\S\\yz一\\z0\\z遊民\\z0\\z0\\z0|";
        let characters = roster(data).unwrap();
        assert_eq!(characters.len(), 1);
        assert_eq!(characters[0].name, "勇者 |一");
        assert_eq!(characters[0].job, "遊民");
        assert_eq!(characters[0].level, 12);
    }

    #[test]
    fn empty_roster_and_truncated_roster_are_distinct() {
        assert!(roster("").unwrap().is_empty());
        assert!(roster("勇者|1|").is_err());
    }
}
