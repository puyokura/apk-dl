//! Play が要求する gzip + base64（標準アルファベット、パディング無し）の符号化。

const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    let mut acc = 0u32;
    let mut bits = 0u32;
    for c in text.chars() {
        if c == '=' || c.is_whitespace() {
            continue;
        }
        let idx = TABLE.iter().position(|&t| t as char == c)? as u32;
        acc = (acc << 6) | idx;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}
