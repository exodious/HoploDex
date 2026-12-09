//! The `hdpreview` protocol's addresses. The desktop app answers them
//! (its `services/preview/protocol_handler.rs`).

/// The scheme's name, as registered in `main.rs`.
pub const SCHEME: &str = "hdpreview";

/// A token as it appears in a URL: 32 lowercase hex digits.
pub fn token_hex(token: &[u8; 16]) -> String {
    token.iter().map(|b| format!("{b:02x}")).collect()
}

/// The path of the document served under `token`.
pub fn document_path(token: &[u8; 16]) -> String {
    format!("/{}/document.pdf", token_hex(token))
}

/// The URL the surface is sent to for the document under `token`. On Windows
/// wry serves a custom scheme as `http://<scheme>.localhost`, on the others as
/// `<scheme>://localhost`.
pub fn document_url(token: &[u8; 16]) -> String {
    format!("{}{}", base_url(), document_path(token))
}

#[cfg(windows)]
fn base_url() -> String {
    format!("http://{SCHEME}.localhost")
}

#[cfg(not(windows))]
fn base_url() -> String {
    format!("{SCHEME}://localhost")
}

/// Whether `url` is the address of a document served under `token`, in the
/// form the web view reports it (any host form of this scheme).
pub fn is_document_url(url: &url::Url, token: &[u8; 16]) -> bool {
    let host_ok = url.scheme() == SCHEME
        || (url.scheme() == "http" && url.host_str() == Some(&format!("{SCHEME}.localhost")));
    host_ok && url.path() == document_path(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_32_hex_digits_and_the_path_ends_in_document_pdf() {
        let token = [0xab; 16];
        assert_eq!(token_hex(&token), "ab".repeat(16));
        assert_eq!(document_path(&token), format!("/{}/document.pdf", "ab".repeat(16)));
    }

    #[test]
    fn a_document_url_is_recognized_in_the_form_the_web_view_reports_it() {
        let token = [7; 16];
        let url: url::Url = document_url(&token).parse().unwrap();
        assert!(is_document_url(&url, &token));
        assert!(!is_document_url(&url, &[8; 16]));
        let other: url::Url =
            format!("https://example.com{}", document_path(&token)).parse().unwrap();
        assert!(!is_document_url(&other, &token));
    }
}
