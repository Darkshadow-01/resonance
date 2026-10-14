use crate::error::AppResult;
use serde::Serialize;

/// Result of Subsonic token derivation: `token` is `md5(password + salt)` as
/// lowercase hex, `salt` echoes the salt the caller supplied (the frontend
/// sends both back so login can store them together).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenDerivation {
    pub token: String,
    pub salt: String,
}

/// Derive the Subsonic authentication token `md5(password + salt)` in Rust so
/// the raw password never has to be hashed in webview JS (a compromised npm
/// dependency in the renderer could otherwise capture it in plaintext).
///
/// Semantics follow the official spec (https://docs.subsonic.org/pages/api.jsp,
/// "Authentication" section): concatenate password + salt, UTF-8 encode, MD5,
/// lowercase 32-char hex.
#[tauri::command]
pub fn derive_subsonic_token(password: String, salt: String) -> AppResult<TokenDerivation> {
    Ok(TokenDerivation {
        token: format!("{:x}", md5::compute(format!("{password}{salt}"))),
        salt,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn matches_official_spec_example() {
        // https://docs.subsonic.org/pages/api.jsp — "if the password is sesame
        // and the random salt is c19b2d, then token = md5("sesamec19b2d") =
        // 26719a1196d2a940705a59634eb18eab".
        let d = derive_subsonic_token("sesame".into(), "c19b2d".into()).unwrap();
        assert_eq!(d.token, "26719a1196d2a940705a59634eb18eab");
        assert_eq!(d.salt, "c19b2d");
    }

    #[test]
    fn matches_known_vector_password_plus_salt() {
        // md5("mypasswordabc123")
        let d = derive_subsonic_token("mypassword".into(), "abc123".into()).unwrap();
        assert_eq!(d.token, "0298f4ca3997558a3018df526451552d");
    }

    #[test]
    fn empty_input_is_standard_md5() {
        let d = derive_subsonic_token(String::new(), String::new()).unwrap();
        assert_eq!(d.token, "d41d8cd98f00b204e9800998ecf8427e");
    }

    #[test]
    fn token_is_lowercase_32_hex() {
        let d = derive_subsonic_token("hunter2".into(), "s4lt".into()).unwrap();
        assert_eq!(d.token.len(), 32);
        assert!(d
            .token
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    }

    #[test]
    fn different_salt_yields_different_token() {
        let a = derive_subsonic_token("pass".into(), "salt1".into()).unwrap();
        let b = derive_subsonic_token("pass".into(), "salt2".into()).unwrap();
        assert_ne!(a.token, b.token);
    }

    #[test]
    fn serializes_to_camel_case_shape() {
        let d = derive_subsonic_token("pw".into(), "slt".into()).unwrap();
        let v = serde_json::to_value(&d).unwrap();
        let obj = v.as_object().unwrap();
        assert_eq!(obj.len(), 2);
        assert_eq!(v["token"], d.token);
        assert_eq!(v["salt"], "slt");
    }
}
