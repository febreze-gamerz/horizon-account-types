//! Offline accounts: a player name typed in, with no sign-in and no ownership check. The UUID is
//! the one Minecraft's offline mode derives from the name (`UUID.nameUUIDFromBytes` of
//! `OfflinePlayer:<name>`), so a server in offline mode gives the same player the same identity.
//! Nothing here reaches the network, and no secret is kept: an offline account holds only its name
//! and UUID in accounts.json, so it can never carry a Microsoft token.

use md5::{Digest, Md5};

/// What Minecraft accepts as a player name: 3 to 16 letters, digits or underscores.
pub const NAME_MIN: usize = 3;
pub const NAME_MAX: usize = 16;

/// Why a name is refused, for the player to read.
#[derive(Debug, PartialEq, Eq)]
pub enum NameError {
    Length,
    Characters,
}

impl NameError {
    pub fn message(&self) -> &'static str {
        match self {
            Self::Length => "A Minecraft username has 3 to 16 characters.",
            Self::Characters => {
                "A Minecraft username uses only letters, digits and underscores (_)."
            }
        }
    }
}

/// Checks `name` against Minecraft's username rules.
pub fn check_name(name: &str) -> Result<(), NameError> {
    let len = name.chars().count();
    if !(NAME_MIN..=NAME_MAX).contains(&len) {
        return Err(NameError::Length);
    }
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(NameError::Characters);
    }
    Ok(())
}

/// The offline UUID for `name`, undashed and lowercase: MD5 of `OfflinePlayer:<name>` with the
/// version set to 3 and the RFC 4122 variant, as Java's `UUID.nameUUIDFromBytes` does it.
pub fn offline_uuid(name: &str) -> String {
    let mut bytes: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}").as_bytes()).into();
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_minecrafts_rules() {
        assert_eq!(check_name("Notch"), Ok(()));
        assert_eq!(check_name("jeb_"), Ok(()));
        assert_eq!(check_name("abc"), Ok(()));
        assert_eq!(check_name("abcdefghijklmnop"), Ok(()));
        assert_eq!(check_name("ab"), Err(NameError::Length));
        assert_eq!(check_name("abcdefghijklmnopq"), Err(NameError::Length));
        assert_eq!(check_name("no spaces"), Err(NameError::Characters));
        assert_eq!(check_name("dash-name"), Err(NameError::Characters));
        assert_eq!(check_name("héllo"), Err(NameError::Characters));
    }

    #[test]
    fn offline_uuid_matches_the_vanilla_derivation() {
        // Reference values computed separately (MD5 of "OfflinePlayer:<name>" with the version
        // and variant bits set), not by this code.
        assert_eq!(offline_uuid("Notch"), "b50ad385829d3141a2167e7d7539ba7f");
        assert_eq!(offline_uuid("jeb_"), "a762f5604fce3236812ab80efff0b62b");
        assert_eq!(offline_uuid("Steve"), "5627dd98e6be3c21b8a8e92344183641");
    }

    #[test]
    fn the_same_name_always_gives_the_same_uuid() {
        assert_eq!(offline_uuid("Notch"), offline_uuid("Notch"));
        assert_ne!(offline_uuid("Notch"), offline_uuid("notch"));
    }
}
