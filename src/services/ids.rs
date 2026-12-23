use rand::random_range;

const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

fn chunk(len: usize) -> String {
    (0..len)
        .map(|_| ALPHABET[random_range(0..ALPHABET.len())] as char)
        .collect()
}

pub fn order_key() -> String {
    format!("LUCH-{}-{}", chunk(4), chunk(4))
}

pub fn hex_token(bytes: usize) -> String {
    (0..bytes)
        .map(|_| format!("{:02x}", rand::random::<u8>()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn order_key_has_expected_shape() {
        let key = order_key();
        let parts: Vec<&str> = key.split('-').collect();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], "LUCH");
        for part in &parts[1..] {
            assert_eq!(part.len(), 4);
            assert!(part.bytes().all(|b| ALPHABET.contains(&b)));
        }
    }

    #[test]
    fn order_keys_do_not_repeat() {
        let keys: HashSet<String> = (0..2000).map(|_| order_key()).collect();
        assert_eq!(keys.len(), 2000);
    }

    #[test]
    fn hex_token_is_hex_of_requested_length() {
        let token = hex_token(24);
        assert_eq!(token.len(), 48);
        assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
