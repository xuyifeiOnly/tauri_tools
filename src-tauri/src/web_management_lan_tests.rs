use super::*;
use crate::{
    config::{Config, Mapping},
    share_management::ShareManagement,
    web_auth::WebAuth,
};
use axum::{http::header, response::Response};
use serde_json::{json, Value};

struct Fixture {
    config: Config,
    access: std::sync::Arc<AccessStore>,
    auth: WebAuth,
    service: ShareManagement,
    session: String,
}
impl Fixture {
    async fn request(
        &self,
        peer: &str,
        method: &str,
        cookie: &str,
        command: Option<&Value>,
        body: Value,
        view: &str,
    ) -> Response {
        let mut request = Request::builder()
            .method(method)
            .uri("/?__suixiang=management-v1")
            .header("cookie", cookie)
            .header("host", "192.168.1.10:20005")
            .header("origin", "http://192.168.1.10:20005")
            .header("sec-fetch-site", "same-origin")
            .header("content-type", "application/json")
            .header("x-suixiang-view", view)
            .header("x-forwarded-for", "127.0.0.1");
        if let Some(command) = command {
            request = request.header("x-suixiang-command", command.to_string());
        }
        let mut request = request.body(Body::from(body.to_string())).unwrap();
        request
            .extensions_mut()
            .insert(ConnectInfo(peer.parse::<std::net::SocketAddr>().unwrap()));
        crate::web_management::dispatch(
            &self.config,
            &self.access,
            &self.auth,
            &self.service,
            &mut request,
        )
        .await
    }
    async fn mutate(&self, command: Value, input: Value) -> Value {
        let challenge = self
            .request(
                "192.168.1.2:3456",
                "GET",
                &self.session,
                Some(&command),
                Value::Null,
                "",
            )
            .await;
        assert_eq!(challenge.status(), 200);
        let cookie = format!(
            "{}; {}",
            self.session,
            challenge.headers()[header::SET_COOKIE]
                .to_str()
                .unwrap()
                .split(';')
                .next()
                .unwrap()
        );
        let challenge = body_json(challenge).await;
        let response = self
            .request(
                "192.168.1.2:3456",
                "POST",
                &cookie,
                None,
                json!({"challenge":challenge["challenge"],"command":command,"input":input}),
                "",
            )
            .await;
        assert_eq!(response.status(), 200);
        body_json(response).await
    }
}
async fn body_json(response: Response) -> Value {
    serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap(),
    )
    .unwrap()
}

#[tokio::test]
async fn private_admin_can_manage_only_lan_enabled_shares() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("document.md"), "# LAN").unwrap();
    let access = AccessStore::load(dir.path().join("access.json")).unwrap();
    access
        .set_admin("admin".into(), "password123".into())
        .await
        .unwrap();
    let auth = WebAuth::new(access.clone());
    let session = auth.test_management_session();
    let mut config = Config::default();
    for (id, enabled, allow_lan) in [
        ("lan", true, true),
        ("private", true, false),
        ("disabled", false, true),
    ] {
        config.mappings.push(Mapping {
            id: id.into(),
            name: id.into(),
            route: id.into(),
            local_path: dir.path().to_string_lossy().into(),
            enabled,
            allow_lan,
            username: String::new(),
            password_hash: String::new(),
        });
    }
    let service = ShareManagement::new(config.clone(), access.clone());
    let f = Fixture {
        config,
        access,
        auth,
        service,
        session,
    };
    let command = json!({"operation":"create","mappingId":"lan","relative":"document.md"});
    // Anonymous peers still need an administrator session; headers cannot spoof the TCP peer.
    for (peer, cookie, status) in [
        ("192.168.1.2:1", "", 401),
        ("8.8.8.8:1", f.session.as_str(), 403),
    ] {
        assert_eq!(
            f.request(peer, "GET", cookie, Some(&command), Value::Null, "")
                .await
                .status(),
            status
        );
    }
    for view in ["visits", "geo"] {
        assert_eq!(
            f.request("192.168.1.2:1", "GET", &f.session, None, Value::Null, view)
                .await
                .status(),
            403
        );
    }
    for id in ["private", "disabled"] {
        let command = json!({"operation":"create","mappingId":id,"relative":""});
        assert_eq!(
            f.request(
                "192.168.1.2:1",
                "GET",
                &f.session,
                Some(&command),
                Value::Null,
                ""
            )
            .await
            .status(),
            403
        );
    }
    // A challenge issued through loopback for a hidden directory cannot be used over LAN.
    let hidden_command = json!({"operation":"create","mappingId":"private","relative":""});
    let challenge = f
        .request(
            "127.0.0.1:1",
            "GET",
            &f.session,
            Some(&hidden_command),
            Value::Null,
            "",
        )
        .await;
    assert_eq!(challenge.status(), 200);
    let cookie = format!(
        "{}; {}",
        f.session,
        challenge.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
    );
    let challenge = body_json(challenge).await;
    assert_eq!(f.request("192.168.1.2:1","POST",&cookie,None,
        json!({"challenge":challenge["challenge"],"command":hidden_command,"input":{"new":{"mappingId":"private","relative":"","name":"hidden","password":null,"expiresAt":null}}}),"").await.status(),403);
    let created=f.mutate(command,json!({"new":{"mappingId":"lan","relative":"document.md","name":"LAN document","password":"secret123","expiresAt":crate::access_auth::now()+3600}})).await;
    assert_eq!(created["result"]["passwordProtected"], true);
    let id = created["result"]["id"].as_str().unwrap();
    let hidden = f
        .service
        .create(crate::access::NewShare {
            mapping_id: "private".into(),
            relative: String::new(),
            name: "hidden record".into(),
            password: None,
            expires_at: None,
        })
        .await
        .unwrap();
    let listed = body_json(
        f.request("192.168.1.2:1", "GET", &f.session, None, Value::Null, "")
            .await,
    )
    .await;
    assert_eq!(listed["shares"].as_array().unwrap().len(), 1);
    assert_eq!(listed["shares"][0]["id"], id);
    for op in ["update", "revoke", "delete"] {
        assert_eq!(
            f.request(
                "192.168.1.2:1",
                "GET",
                &f.session,
                Some(&json!({"operation":op,"id":hidden.id})),
                Value::Null,
                ""
            )
            .await
            .status(),
            403
        );
    }
    let updated = f
        .mutate(
            json!({"operation":"update","id":id}),
            json!({"update":{"name":"edited","expiresAt":null,"passwordChange":"clear"}}),
        )
        .await;
    assert_eq!(updated["result"]["passwordProtected"], false);
    f.mutate(json!({"operation":"revoke","id":id}), Value::Null)
        .await;
    f.mutate(json!({"operation":"delete","id":id}), Value::Null)
        .await;
    assert_eq!(f.access.snapshot().shares.len(), 1);
    assert!(dir.path().join("document.md").exists());
}

#[test]
fn only_loopback_and_private_peers_can_manage() {
    for ip in [
        "127.0.0.1",
        "192.168.1.2",
        "10.1.1.2",
        "172.16.1.2",
        "::1",
        "fd12::1",
    ] {
        assert!(crate::web_management::management_peer(ip.parse().unwrap()));
    }
    for ip in [
        "8.8.8.8",
        "172.32.1.2",
        "100.64.1.2",
        "0.0.0.0",
        "fe80::1",
        "2001:4860::1",
    ] {
        assert!(!crate::web_management::management_peer(ip.parse().unwrap()));
    }
}
