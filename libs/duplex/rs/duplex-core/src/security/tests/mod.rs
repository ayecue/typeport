#[path = "support/mod.rs"]
mod support;

use support::{
    BUFFER, EPHEMERAL, NO_IDENTITY, PROLOGUE, STATIC, create_snow_handshake, read, write,
};

use super::handshake::{Handshake, Step};
use super::noise::{CipherState, PROTOCOL_NAME, TAG_LEN};
use super::{Security, SecurityRole};

#[test]
fn should_complete_a_handshake_snow_initiates() {
    let security = Security::new(SecurityRole::Responder);
    let mut local_handshake = Handshake::new(SecurityRole::Responder, PROLOGUE, STATIC, EPHEMERAL);
    let mut snow_handshake = create_snow_handshake(SecurityRole::Initiator);
    let first = write(&mut snow_handshake, &[]);
    let Ok(Step::Send(second)) = local_handshake.read(&security, &first) else {
        panic!("replies to the first message");
    };
    let proof = read(&mut snow_handshake, &second);
    let third = write(&mut snow_handshake, &NO_IDENTITY);
    let Ok(Step::Complete(None, mut outcome)) = local_handshake.read(&security, &third) else {
        panic!("ends with the third message");
    };

    assert_eq!(proof, NO_IDENTITY);

    let mut transport = snow_handshake
        .into_transport_mode()
        .expect("the handshake is complete");
    let mut ciphertext = vec![0; BUFFER];
    let length = transport
        .write_message(b"to the responder", &mut ciphertext)
        .expect("snow encrypts the batch");

    assert_eq!(
        outcome
            .receive_cipher
            .decrypt(&[], &ciphertext[..length])
            .as_deref(),
        Some(b"to the responder".as_slice())
    );

    let reply = outcome.send_cipher.encrypt(&[], b"to the initiator");
    let mut plaintext = vec![0; BUFFER];
    let length = transport
        .read_message(&reply, &mut plaintext)
        .expect("snow decrypts the batch");

    assert_eq!(&plaintext[..length], b"to the initiator");
}

#[test]
fn should_complete_a_handshake_snow_responds_to() {
    let security = Security::new(SecurityRole::Initiator);
    let mut local_handshake = Handshake::new(SecurityRole::Initiator, PROLOGUE, STATIC, EPHEMERAL);
    let mut snow_handshake = create_snow_handshake(SecurityRole::Responder);
    let first = local_handshake.start();

    read(&mut snow_handshake, &first);

    let second = write(&mut snow_handshake, &NO_IDENTITY);
    let Ok(Step::Complete(Some(third), mut outcome)) = local_handshake.read(&security, &second)
    else {
        panic!("replies to the second message, and ends");
    };
    let proof = read(&mut snow_handshake, &third);

    assert_eq!(proof, NO_IDENTITY);

    let mut transport = snow_handshake
        .into_transport_mode()
        .expect("the handshake is complete");
    let ciphertext = outcome.send_cipher.encrypt(&[], b"to the responder");
    let mut plaintext = vec![0; BUFFER];
    let length = transport
        .read_message(&ciphertext, &mut plaintext)
        .expect("snow decrypts the batch");

    assert_eq!(&plaintext[..length], b"to the responder");
}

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
