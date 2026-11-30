use crate::secure_fs::OpenedResource;
use axum::{
    body::Body,
    extract::Request,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

// Multiple ranges and unknown units are ignored. Invalid single byte ranges are 416.
fn range(value: &str, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(value) = value.strip_prefix("bytes=") else {
        return Ok(None);
    };
    if value.contains(',') {
        return Ok(None);
    }
    let (start, end) = value.split_once('-').ok_or(())?;
    let number = |v: &str| -> Result<u64, ()> {
        if v.is_empty() || !v.bytes().all(|c| c.is_ascii_digit()) {
            return Err(());
        }
        v.parse().map_err(|_| ())
    };
    if size == 0 {
        return Err(());
    }
    if start.is_empty() {
        let length = number(end)?;
        if length == 0 {
            return Err(());
        }
        return Ok(Some((size.saturating_sub(length), size - 1)));
    }
    let start = number(start)?;
    let end = if end.is_empty() {
        size - 1
    } else {
        number(end)?.min(size - 1)
    };
    if start >= size || start > end {
        return Err(());
    }
    Ok(Some((start, end)))
}

pub fn respond(
    resource: OpenedResource,
    request: &Request,
    attachment: bool,
) -> impl std::future::Future<Output = Response> + Send + 'static {
    let method = request.method().clone();
    let headers = request.headers().clone();
    async move {
        if !resource.metadata.is_file() {
            return StatusCode::NOT_FOUND.into_response();
        }
        let head = method == "HEAD";
        if method != "GET" && !head {
            return StatusCode::METHOD_NOT_ALLOWED.into_response();
        }
        let size = resource.metadata.len();
        let selection = headers
            .get(header::RANGE)
            .map(|v| v.to_str().map_err(|_| ()).and_then(|v| range(v, size)))
            .unwrap_or(Ok(None));
        let mut response = Response::new(Body::empty());
        let (start, length) = match selection {
            Err(()) => {
                *response.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
                response.headers_mut().insert(
                    header::CONTENT_RANGE,
                    format!("bytes */{size}").parse().unwrap(),
                );
                (0, 0)
            }
            Ok(Some((start, end))) => {
                *response.status_mut() = StatusCode::PARTIAL_CONTENT;
                response.headers_mut().insert(
                    header::CONTENT_RANGE,
                    format!("bytes {start}-{end}/{size}").parse().unwrap(),
                );
                (start, end - start + 1)
            }
            Ok(None) => (0, size),
        };
        response
            .headers_mut()
            .insert(header::CONTENT_LENGTH, length.into());
        response
            .headers_mut()
            .insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            mime_guess::from_path(&resource.name)
                .first_or_octet_stream()
                .as_ref()
                .parse()
                .unwrap(),
        );
        for (key, value) in [
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::REFERRER_POLICY, "no-referrer"),
        ] {
            response.headers_mut().insert(key, value.parse().unwrap());
        }
        if attachment {
            response.headers_mut().insert(
                header::CONTENT_DISPOSITION,
                format!(
                    "attachment; filename=\"download\"; filename*=UTF-8''{}",
                    percent_encoding::utf8_percent_encode(
                        &resource.name,
                        percent_encoding::NON_ALPHANUMERIC
                    )
                )
                .parse()
                .unwrap(),
            );
        }
        if !head && length > 0 {
            let mut file = tokio::fs::File::from_std(resource.file);
            if file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
            *response.body_mut() =
                Body::from_stream(ReaderStream::with_capacity(file.take(length), 64 * 1024));
        }
        response
    }
}

#[cfg(test)]
#[path = "file_response_tests.rs"]
mod tests;
