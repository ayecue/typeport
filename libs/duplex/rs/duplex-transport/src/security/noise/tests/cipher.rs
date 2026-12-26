use crate::security::noise::{CipherState, TAG_LEN};

#[test]
fn should_refuse_a_modified_or_truncated_batch() {
    let key = [7; 32];
    let ciphertext = CipherState::from_key(key).encrypt(b"header", b"a batch");
    let mut changed = ciphertext.clone();

    changed[0] ^= 1;

    let decrypt = |ad: &[u8], ciphertext: &[u8]| CipherState::from_key(key).decrypt(ad, ciphertext);

    assert_eq!(
        decrypt(b"header", &ciphertext).as_deref(),
        Some(b"a batch".as_slice())
    );
    assert_eq!(decrypt(b"header", &changed), None);
    assert_eq!(decrypt(b"header", &ciphertext[..TAG_LEN - 1]), None);
    assert_eq!(decrypt(b"another header", &ciphertext), None);
}
