use super::*;

/// Recorded Phase 0 frames; tickets in them were redacted when recorded.
pub(crate) const FRAMES: &[(&str, &str)] = &[
    (
        "g2",
        include_str!(
            "../../../../../../docs/plans/2026-12-07-t3-chat-host-phase0/frames/g2.ndjson"
        ),
    ),
    (
        "g2c",
        include_str!(
            "../../../../../../docs/plans/2026-12-07-t3-chat-host-phase0/frames/g2c.ndjson"
        ),
    ),
    (
        "stop",
        include_str!(
            "../../../../../../docs/plans/2026-12-07-t3-chat-host-phase0/frames/stop.ndjson"
        ),
    ),
];

fn recorded(direction: &str) -> Vec<(String, Value)> {
    FRAMES
        .iter()
        .flat_map(|(name, text)| {
            text.lines().enumerate().filter_map(move |(index, line)| {
                let entry: Value = serde_json::from_str(line).ok()?;
                (entry["dir"] == direction)
                    .then(|| (format!("{name}:{}", index + 1), entry["frame"].clone()))
            })
        })
        .collect()
}

#[test]
fn every_recorded_request_round_trips() {
    let requests = recorded("ws>");
    assert!(requests.len() > 10, "{}", requests.len());
    for (at, frame) in requests {
        assert_eq!(frame["_tag"], "Request", "{at}");
        let rebuilt = ClientFrame::Request {
            id: frame["id"].as_str().unwrap().to_owned(),
            tag: frame["tag"].as_str().unwrap().to_owned(),
            payload: frame["payload"].clone(),
        };
        assert_eq!(rebuilt.to_json(), frame, "{at}");
    }
}

#[test]
fn every_recorded_server_frame_decodes_to_a_known_frame() {
    let frames = recorded("ws<");
    assert!(frames.len() > 10, "{}", frames.len());
    for (at, frame) in frames {
        let decoded = ServerFrame::decode(&frame.to_string()).unwrap();
        assert!(
            !matches!(decoded, ServerFrame::Unknown(_)),
            "{at}: {decoded:?}"
        );
    }
}

#[test]
fn die_and_fail_are_distinct_causes() {
    let die = r#"{"_tag":"Exit","requestId":"1","exit":{"_tag":"Failure","cause":[{"_tag":"Die","defect":"Missing key\n  at [\"createdBy\"]"}]}}"#;
    let fail = r#"{"_tag":"Exit","requestId":"4","exit":{"_tag":"Failure","cause":[{"_tag":"Fail","error":{"_tag":"OrchestrationV2DispatchCommandError","message":"Thread g2c-create-1 already exists."}}]}}"#;
    match ServerFrame::decode(die).unwrap() {
        ServerFrame::Exit {
            request_id,
            exit: Exit::Failure(causes),
        } => {
            assert_eq!(request_id, "1");
            assert!(
                matches!(&causes[..], [ExitCause::Die(defect)] if defect.contains("createdBy"))
            );
        }
        other => panic!("{other:?}"),
    }
    match ServerFrame::decode(fail).unwrap() {
        ServerFrame::Exit {
            exit: Exit::Failure(causes),
            ..
        } => {
            assert!(matches!(&causes[..], [ExitCause::Fail(error)]
                if error["_tag"] == "OrchestrationV2DispatchCommandError"));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn chunks_pings_and_unknown_frames() {
    assert_eq!(
        ServerFrame::decode(r#"{"_tag":"Chunk","requestId":"3","values":[1,2]}"#),
        Some(ServerFrame::Chunk {
            request_id: "3".into(),
            values: vec![1.into(), 2.into()]
        })
    );
    assert_eq!(
        ServerFrame::decode(r#"{"_tag":"Ping"}"#),
        Some(ServerFrame::Ping)
    );
    assert_eq!(
        ServerFrame::decode(r#"{"_tag":"Pong"}"#),
        Some(ServerFrame::Pong)
    );
    assert_eq!(
        ServerFrame::decode(r#"{"_tag":"ClientProtocolError","x":1}"#),
        Some(ServerFrame::Unknown("ClientProtocolError".into()))
    );
    assert_eq!(
        ServerFrame::decode(
            r#"{"_tag":"Exit","requestId":"1","exit":{"_tag":"Failure","cause":[{"_tag":"Sequential"}]}}"#
        ),
        Some(ServerFrame::Exit {
            request_id: "1".into(),
            exit: Exit::Failure(vec![ExitCause::Unknown(
                serde_json::json!({"_tag":"Sequential"})
            )]),
        })
    );
    assert_eq!(ServerFrame::decode("[]"), None);
}

#[test]
fn client_control_frames() {
    assert_eq!(
        ClientFrame::Ack {
            request_id: "7".into()
        }
        .to_json(),
        serde_json::json!({"_tag":"Ack","requestId":"7"})
    );
    assert_eq!(
        ClientFrame::Interrupt {
            request_id: "7".into()
        }
        .to_json(),
        serde_json::json!({"_tag":"Interrupt","requestId":"7","interruptors":[]})
    );
    assert_eq!(
        ClientFrame::Pong.to_json(),
        serde_json::json!({"_tag":"Pong"})
    );
}
