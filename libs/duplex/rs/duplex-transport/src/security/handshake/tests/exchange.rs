#[path = "support/exchange.rs"]
mod support;

use support::SnowPeer;

use crate::security::handshake::{Handshake, Step};
use crate::security::{Security, SecurityRole};

#[test]
fn should_complete_a_handshake_snow_initiates() {
    let security = Security::new(SecurityRole::Responder);
    let mut local_handshake = Handshake::new(
        SecurityRole::Responder,
        SnowPeer::PROLOGUE,
        SnowPeer::STATIC,
        SnowPeer::EPHEMERAL,
    );
    let mut snow_handshake = SnowPeer::new(SecurityRole::Initiator);
    let first = snow_handshake.write(&[]);
    let Ok(Step::Send(second)) = local_handshake.read(&security, &first) else {
        panic!("replies to the first message");
    };
    let proof = snow_handshake.read(&second);
    let third = snow_handshake.write(&SnowPeer::NO_IDENTITY);
    let Ok(Step::Complete(None, mut outcome)) = local_handshake.read(&security, &third) else {
        panic!("ends with the third message");
    };

    assert_eq!(proof, SnowPeer::NO_IDENTITY);

    let mut transport = snow_handshake.into_transport();
    let mut ciphertext = vec![0; SnowPeer::BUFFER];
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
    let mut plaintext = vec![0; SnowPeer::BUFFER];
    let length = transport
        .read_message(&reply, &mut plaintext)
        .expect("snow decrypts the batch");

    assert_eq!(&plaintext[..length], b"to the initiator");
}

#[test]
fn should_complete_a_handshake_snow_responds_to() {
    let security = Security::new(SecurityRole::Initiator);
    let mut local_handshake = Handshake::new(
        SecurityRole::Initiator,
        SnowPeer::PROLOGUE,
        SnowPeer::STATIC,
        SnowPeer::EPHEMERAL,
    );
    let mut snow_handshake = SnowPeer::new(SecurityRole::Responder);
    let first = local_handshake.start();

    snow_handshake.read(&first);

    let second = snow_handshake.write(&SnowPeer::NO_IDENTITY);
    let Ok(Step::Complete(Some(third), mut outcome)) = local_handshake.read(&security, &second)
    else {
        panic!("replies to the second message, and ends");
    };
    let proof = snow_handshake.read(&third);

    assert_eq!(proof, SnowPeer::NO_IDENTITY);

    let mut transport = snow_handshake.into_transport();
    let ciphertext = outcome.send_cipher.encrypt(&[], b"to the responder");
    let mut plaintext = vec![0; SnowPeer::BUFFER];
    let length = transport
        .read_message(&ciphertext, &mut plaintext)
        .expect("snow decrypts the batch");

    assert_eq!(&plaintext[..length], b"to the responder");
}
