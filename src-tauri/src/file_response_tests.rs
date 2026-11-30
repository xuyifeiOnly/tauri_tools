use super::*;
use crate::secure_fs::SecureRoot;

#[tokio::test]
async fn get_head_and_range_boundaries() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("file.txt"), "abcdef").unwrap();
    let root = SecureRoot::open(d.path()).unwrap();
    for (range, status, body) in [
        (None, 200, "abcdef"),
        (Some("bytes=1-3"), 206, "bcd"),
        (Some("bytes=4-"), 206, "ef"),
        (Some("bytes=-2"), 206, "ef"),
        (Some("bytes=0-99"), 206, "abcdef"),
        (Some("bytes=-99"), 206, "abcdef"),
        (Some("bytes=6-"), 416, ""),
        (Some("bytes=3-1"), 416, ""),
        (Some("bytes=-0"), 416, ""),
        (Some("bytes=no"), 416, ""),
        (Some("bytes=0-1,3-4"), 200, "abcdef"),
    ] {
        let mut request = Request::builder();
        if let Some(range) = range {
            request = request.header(header::RANGE, range);
        }
        let request = request.body(Body::empty()).unwrap();
        let response = respond(root.open_relative("file.txt").unwrap(), &request, false).await;
        assert_eq!(response.status().as_u16(), status, "{range:?}");
        if status == 416 {
            assert_eq!(response.headers()[header::CONTENT_RANGE], "bytes */6");
        }
        assert_eq!(
            response.headers()[header::CONTENT_LENGTH],
            body.len().to_string()
        );
        assert_eq!(
            axum::body::to_bytes(response.into_body(), 100)
                .await
                .unwrap()
                .as_ref(),
            body.as_bytes()
        );
    }
    let request = Request::builder()
        .method("HEAD")
        .header(header::RANGE, "bytes=1-3")
        .body(Body::empty())
        .unwrap();
    let response = respond(root.open_relative("file.txt").unwrap(), &request, true).await;
    assert_eq!(response.status(), 206);
    assert_eq!(response.headers()[header::CONTENT_LENGTH], "3");
    assert!(response.headers().contains_key(header::CONTENT_DISPOSITION));
    assert!(axum::body::to_bytes(response.into_body(), 100)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn zero_byte_and_large_sparse_file_are_streamed() {
    let d = tempfile::tempdir().unwrap();
    std::fs::File::create(d.path().join("empty")).unwrap();
    let file = std::fs::File::create(d.path().join("large")).unwrap();
    file.set_len(8 * 1024 * 1024 * 1024).unwrap();
    let root = SecureRoot::open(d.path()).unwrap();
    for (name, range, status, length) in [
        ("empty", None, 200, "0"),
        ("empty", Some("bytes=0-"), 416, "0"),
        ("large", Some("bytes=8589934590-"), 206, "2"),
    ] {
        let mut request = Request::builder();
        if let Some(range) = range {
            request = request.header(header::RANGE, range);
        }
        let request = request.body(Body::empty()).unwrap();
        let response = respond(root.open_relative(name).unwrap(), &request, false).await;
        assert_eq!(response.status().as_u16(), status);
        assert_eq!(response.headers()[header::CONTENT_LENGTH], length);
        let bytes = axum::body::to_bytes(response.into_body(), 10)
            .await
            .unwrap();
        assert_eq!(bytes.len().to_string(), length);
    }
}
