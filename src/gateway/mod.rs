mod legacy;

use axum::{
    extract::{
        ws::{Message, WebSocket},
        State, WebSocketUpgrade,
    },
    response::Response,
    routing::get,
    Router,
};
use legacy::Game;
use std::{env, io, time::Duration};
use tokio::{net::TcpListener, time::timeout};
use tower_http::services::ServeDir;
use wire::{Character, Event, Login};

async fn upgrade(State(address): State<String>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(8192)
        .on_upgrade(move |socket| session(socket, address))
}

async fn authenticate(address: &str, command: Login) -> Result<(Game, Vec<Character>), String> {
    let mut game = Game::connect(address)
        .await
        .map_err(|_| "無法連接支援 UTF-8 的遊戲伺服器")?;
    let list = game.login(command).await.map_err(|err| match err.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::InvalidInput => err.to_string(),
        _ => "讀取角色清單失敗".to_owned(),
    })?;
    Ok((game, list))
}

async fn session(mut socket: WebSocket, address: String) {
    let Ok(Some(Ok(Message::Text(text)))) = timeout(Duration::from_secs(30), socket.recv()).await
    else {
        return;
    };
    let Ok(login) = serde_json::from_str(&text) else {
        return;
    };
    let result = timeout(Duration::from_secs(10), authenticate(&address, login)).await;
    let (mut game, mut roster) = match result {
        Ok(Ok(session)) => session,
        failure => {
            let reason = match failure {
                Ok(Err(reason)) => reason,
                _ => "遊戲伺服器回應逾時".into(),
            };
            send_event(&mut socket, Event::Error(reason)).await;
            return;
        }
    };
    if !send_event(&mut socket, Event::Characters(roster.clone())).await {
        return;
    }
    loop {
        let frame = tokio::select! {
            frame = socket.recv() => frame,
            _ = game.line() => break,
        };
        let text = match frame {
            Some(Ok(Message::Text(text))) => text,
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            _ => break,
        };
        let event = match serde_json::from_str(&text) {
            Ok(command) => {
                match timeout(Duration::from_secs(10), game.change(command, &mut roster)).await {
                    Ok(Ok(event)) => event,
                    _ => break,
                }
            }
            Err(_) => Event::Error("角色管理指令格式錯誤。".into()),
        };
        if !send_event(&mut socket, event).await {
            break;
        }
    }
}

async fn send_event(socket: &mut WebSocket, event: Event) -> bool {
    let Ok(json) = serde_json::to_string(&event) else {
        return false;
    };
    socket.send(Message::Text(json.into())).await.is_ok()
}
pub(super) async fn run() -> io::Result<()> {
    let address = env::var("CGWSV_LISTEN").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let upstream = env::var("CGWSV_UPSTREAM").unwrap_or_else(|_| "127.0.0.1:9030".into());
    let app = Router::new()
        .route("/ws/v1", get(upgrade))
        .with_state(upstream)
        .fallback_service(ServeDir::new("dist/game"));
    let listener = TcpListener::bind(address).await?;
    println!("cgwsv listening on {}", listener.local_addr()?);
    axum::serve(listener, app).await
}
