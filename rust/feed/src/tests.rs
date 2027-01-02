use std::sync::mpsc::Receiver;

use tungstenite::client::IntoClientRequest;

use super::*;

const SOON: Duration = Duration::from_secs(5);

fn server() -> (u16, Receiver<Event>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (send, events) = channel();
    serve(listener, move |event| {
        let _ = send.send(event);
    });
    (port, events)
}

type Client = WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>;

fn connect(port: u16, origin: &str) -> Option<Client> {
    let mut request = format!("ws://127.0.0.1:{port}")
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("origin", origin.parse().unwrap());
    tungstenite::connect(request).ok().map(|(client, _)| client)
}

fn say(client: &mut Client, text: &str) {
    client.send(Message::text(text)).unwrap();
}

const HELLO: &str = r#"{"type":"hello","name":"YouTube"}"#;
/// The first thing the app says.
const CAN_SAID: &str = r#"{"type":"app","can":["read-switch","lines"]}"#;

#[test]
fn a_web_page_is_refused() {
    let (port, _events) = server();
    assert!(connect(port, "https://example.com").is_none());
    assert!(connect(port, "chrome-extension://another").is_none());
    assert!(connect(port, ORIGIN).is_some());
}

#[test]
fn the_extension_installed_from_a_store_is_let_in() {
    let (port, _events) = server();
    // Each store gives it an ID of its own, which takes the place of the one the key fixes.
    for store in [
        "chrome-extension://omiinofhbdeakaoemckhfffniepofeco",
        "chrome-extension://llbinelhomlcohdilonggaeddjefegkh",
    ] {
        assert!(connect(port, store).is_some(), "{store}");
    }
}

#[test]
fn what_the_feed_tells_is_passed_on_and_broken_messages_are_not() {
    let (port, events) = server();
    let mut client = connect(port, ORIGIN).unwrap();
    say(&mut client, HELLO);
    let Ok(Event::Joined { name, reply, .. }) = events.recv_timeout(SOON) else {
        panic!("not joined");
    };
    assert_eq!(name, "YouTube");
    let heard = client.read().unwrap().into_text().unwrap();
    assert_eq!(heard.as_str(), CAN_SAID);
    reply.volume(0.5);
    let heard = client.read().unwrap().into_text().unwrap();
    assert_eq!(heard.as_str(), r#"{"type":"volume","value":0.5}"#);

    say(&mut client, "not json");
    say(&mut client, r#"{"type":"unknown"}"#);
    say(
        &mut client,
        r#"{"type":"track","video":"v","title":"T","language":"vi",
            "lines":[{"start":1.5,"length":2,"text":"Chào."}]}"#,
    );
    let Ok(Event::Track { track, .. }) = events.recv_timeout(SOON) else {
        panic!("no track");
    };
    assert_eq!(
        track.lines,
        [Line {
            start: 1.5,
            length: 2.0,
            text: "Chào.".into()
        }]
    );
    say(
        &mut client,
        r#"{"type":"clock","position":3.5,"playing":true,"rate":1}"#,
    );
    assert!(matches!(
        events.recv_timeout(SOON),
        // A clock that asks for neither is of a feed that only reads.
        Ok(Event::Clock { position, playing: true, read: true, show: false, .. }) if position == 3.5
    ));
    say(
        &mut client,
        r#"{"type":"clock","position":4,"playing":true,"rate":1,"read":false,"show":true}"#,
    );
    assert!(matches!(
        events.recv_timeout(SOON),
        Ok(Event::Clock {
            read: false,
            show: true,
            ..
        })
    ));
    say(&mut client, r#"{"type":"volume","value":0.25}"#);
    assert!(matches!(
        events.recv_timeout(SOON),
        Ok(Event::Volume { value, .. }) if value == 0.25
    ));
    say(&mut client, r#"{"type":"gone"}"#);
    assert!(matches!(events.recv_timeout(SOON), Ok(Event::Gone { .. })));
    client.close(None).unwrap();
    let _ = client.read();
    assert!(matches!(events.recv_timeout(SOON), Ok(Event::Left { .. })));
}

#[test]
fn one_that_does_not_introduce_itself_is_not_heard() {
    let (port, events) = server();
    let mut client = connect(port, ORIGIN).unwrap();
    say(&mut client, r#"{"type":"gone"}"#);
    assert!(client.read().is_err());
    assert!(events.try_recv().is_err());
}

/// What each released extension says, kept as it said it: the app of any later day must hear it
/// all, as the browser updates the extension in its own time. Add the messages of a release
/// whose messages differ; never change these.
#[test]
fn the_messages_of_released_extensions_are_still_understood() {
    let v0_1_0 = [
        r#"{"type":"hello","name":"YouTube"}"#,
        r#"{"type":"track","video":"v","title":"T","language":"en","lines":[{"start":1,"length":2,"text":"Hi."}]}"#,
        r#"{"type":"clock","position":1.5,"playing":true,"rate":1.25,"read":true,"show":false}"#,
        r#"{"type":"volume","value":0.5}"#,
        r#"{"type":"gone"}"#,
    ];
    // A later extension may say more than this app knows of.
    let later = [r#"{"type":"hello","name":"YouTube","more":1}"#];
    for (messages, heard) in [(&v0_1_0[..], 5), (&later[..], 1)] {
        let (port, events) = server();
        let mut client = connect(port, ORIGIN).unwrap();
        for message in messages {
            say(&mut client, message);
        }
        for message in &messages[..heard] {
            assert!(events.recv_timeout(SOON).is_ok(), "{message}");
        }
    }
}

#[test]
fn sentences_are_sent_back_with_their_video_and_times() {
    let (reply, said) = Reply::new();
    reply.lines("v", &[(1.0, 2.5, "Xin chào.")]);
    let message: serde_json::Value = serde_json::from_str(&said.try_recv().unwrap()).unwrap();
    assert_eq!(
        message,
        serde_json::json!({
            "type": "lines",
            "video": "v",
            "lines": [{ "start": 1.0, "end": 2.5, "text": "Xin chào." }],
        })
    );
}

/// The extension asks first: a WebSocket that is refused is listed among its errors.
#[test]
fn a_question_whether_lumina_is_there_is_answered() {
    use std::io::{Read, Write};

    let (port, events) = server();
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(SOON)).unwrap();
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n")
        .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 204"), "{answer}");
    assert!(events.try_recv().is_err());
}
