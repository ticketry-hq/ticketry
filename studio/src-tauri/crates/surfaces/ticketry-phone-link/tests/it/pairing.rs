use reqwest::Method;
use serde_json::json;

use super::link_fixture::{answer, Link};

#[tokio::test]
async fn hello_says_who_this_mac_is_without_a_sign_in() {
    let link = Link::on().await;
    let (status, hello) = answer(link.call(Method::GET, "/hello").send().await.unwrap()).await;
    assert_eq!(status, 200);
    let mac_id = hello["macId"].as_str().unwrap().to_owned();
    assert!(!mac_id.is_empty());
    assert_eq!(
        hello,
        json!({
            "service": "ticketry-phone-link",
            "protocol": 2,
            "macId": mac_id,
            "macName": "Test Mac",
            "appVersion": "1.2.3",
            "edition": "pocock",
        })
    );
}

#[tokio::test]
async fn a_code_pairs_one_phone_however_it_is_typed() {
    let link = Link::on().await;
    let created = link.service.create_code().unwrap();
    assert_eq!(created.address, link.service.status().address);
    let typed = created.code.to_lowercase().replace('-', " ");

    let (status, paired) = answer(link.try_code(&typed).await).await;
    assert_eq!(status, 200);
    assert_eq!(paired["macName"], "Test Mac");
    let devices = link.service.status().devices;
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "Test phone");
    assert_eq!(devices[0].id, paired["deviceId"]);
    assert_eq!(devices[0].last_seen_at, None);

    let (status, refused) = answer(link.try_code(&created.code).await).await;
    assert_eq!((status, &refused["code"]), (403, &json!("code_refused")));
    assert!(refused["message"].is_string());
}

#[tokio::test]
async fn a_wrong_code_is_refused_and_five_of_them_end_the_real_one() {
    let link = Link::on().await;
    let code = link.service.create_code().unwrap().code;
    for _ in 0..5 {
        assert_eq!(link.try_code("AAAA-AAAA").await.status(), 403);
    }
    assert_eq!(link.try_code(&code).await.status(), 403);
    assert!(link.service.status().devices.is_empty());
}

#[tokio::test]
async fn a_nameless_phone_is_refused_without_spending_the_code() {
    let link = Link::on().await;
    let code = link.service.create_code().unwrap().code;
    let nameless = link
        .call(Method::POST, "/pair")
        .json(&json!({ "code": code, "deviceName": " " }))
        .send()
        .await
        .unwrap();
    let (status, refused) = answer(nameless).await;
    assert_eq!(
        (status, &refused["code"]),
        (422, &json!("device_name_invalid"))
    );
    assert_eq!(link.try_code(&code).await.status(), 200);
}

#[tokio::test]
async fn only_a_phone_still_paired_is_let_in() {
    let link = Link::on().await;
    let phone = link.paired().await;
    let other = link.paired().await;
    let asked = json!({ "query": "{ ready }" });
    assert_eq!(phone.post("/graphql", asked.clone()).await.0, 200);
    assert!(link.service.status().devices[0].last_seen_at.is_some());

    for unsigned in [
        link.call(Method::POST, "/graphql"),
        link.call(Method::POST, "/graphql").bearer_auth("made up"),
        link.call(Method::GET, "/runs/run-1/conversation"),
    ] {
        let (status, refused) = answer(unsigned.send().await.unwrap()).await;
        assert_eq!((status, &refused["code"]), (401, &json!("removed")));
    }

    let status = link.service.remove_device(&phone.id).unwrap();
    assert_eq!(status.devices.len(), 1);
    let (status, refused) = phone.post("/graphql", asked.clone()).await;
    assert_eq!((status, &refused["code"]), (401, &json!("removed")));
    assert_eq!(other.post("/graphql", asked).await.0, 200);
}

#[tokio::test]
async fn another_protocol_is_told_to_update_before_anything_else() {
    let link = Link::on().await;
    for request in [
        link.bare(Method::GET, "/hello"),
        link.bare(Method::GET, "/hello")
            .header("x-ticketry-phone-protocol", "1"),
        link.bare(Method::POST, "/graphql"),
    ] {
        let (status, refused) = answer(request.send().await.unwrap()).await;
        assert_eq!((status, &refused["code"]), (426, &json!("needs_update")));
    }
}

#[tokio::test]
async fn an_unknown_call_is_refused_in_the_same_shape() {
    let link = Link::on().await;
    let response = link.call(Method::GET, "/nothing").send().await.unwrap();
    let (status, refused) = answer(response).await;
    assert_eq!((status, &refused["code"]), (404, &json!("not_found")));
}
