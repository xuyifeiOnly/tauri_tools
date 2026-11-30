//! Shared wire contract for new plaintext credentials and incoming Basic headers.
use base64::{engine::general_purpose::STANDARD, Engine};

pub const MAX_BASIC_HEADER_BYTES: usize = 4096;
pub const SHARE_USERNAME: &str = "share";
const BASIC_PREFIX_BYTES: usize = 6;

pub fn basic_header_len(username: &str, password: &str) -> usize {
    BASIC_PREFIX_BYTES + (username.len() + 1 + password.len()).div_ceil(3) * 4
}

pub fn validate_password(username: &str, password: &str) -> Result<(), String> {
    if password.chars().count() < 8
        || password.chars().any(char::is_control)
        || basic_header_len(username, password) > MAX_BASIC_HEADER_BYTES
    {
        return Err(
            "密码须至少8位、不含控制字符，且用户名与密码的Basic认证头不得超过4096字节".into(),
        );
    }
    Ok(())
}

pub fn parse_basic(value: &str) -> Option<(String, String)> {
    if value.len() > MAX_BASIC_HEADER_BYTES {
        return None;
    }
    let (scheme, encoded) = value.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("Basic") || encoded.is_empty() {
        return None;
    }
    let text = String::from_utf8(STANDARD.decode(encoded).ok()?).ok()?;
    if text.chars().any(char::is_control) {
        return None;
    }
    let (user, pass) = text.split_once(':')?;
    Some((user.to_owned(), pass.to_owned()))
}
