//! This device's certificate: the identity's signed statement that this
//! device's key is one of its devices and what the device may do. It is the
//! registration statement the device already signs when it registers, kept
//! with its signatures so the device can show it beside a signature and
//! anyone can check the two without asking a server (the checker is the
//! `flowsta-certificates` crate).
//!
//! Kept beside the identity's files. Nothing in it is secret: two public
//! keys, an opaque install id, what the device may do, a time and
//! signatures. It is shown only to whoever the person signs in to or signs
//! for; it is never published.
//!
//! One is kept per device. A later registration replaces it only when the
//! new one is backed by more: the recovery phrase's signature, which is what
//! an identity with an enrollment key in force requires.
//!
//! Not yet carried: the approval of the device that added this one with a
//! code. That needs the approving device's own certificate to travel in the
//! pairing, which it does not yet. Until then a device added with a code
//! holds a certificate signed by the identity alone.

use crate::commands::AppState;
use crate::key_derivation::public_key_of_seed;
use flowsta_certificates::{Capability, DeviceCertificate};

/// What a Vault device may do: the same four the registration names.
const VAULT_CAPABILITIES: [Capability; 4] = [Capability::Approve, Capability::Login, Capability::Read, Capability::Sign];

fn path(state: &AppState) -> std::path::PathBuf {
    state.identity_root().join("device-certificate.json")
}

/// The certificate of a registration: the same identity, device, install id
/// and time the registration statement carried.
pub(crate) fn issue(
    identity_seed: &[u8; 32],
    device_seed: &[u8; 32],
    install_id: &str,
    issued_at_ms: u64,
    enrollment_seed: Option<&[u8; 32]>,
) -> DeviceCertificate {
    let certificate = DeviceCertificate::issue(identity_seed, public_key_of_seed(device_seed), install_id, &VAULT_CAPABILITIES, issued_at_ms);
    match enrollment_seed {
        Some(seed) => certificate.with_enrollment(seed),
        None => certificate,
    }
}

/// Whether `new` should take the place of `old`: always when `old` is for
/// another key or install (the device was set up again), otherwise only when
/// `new` carries the recovery phrase's signature and `old` does not.
fn replaces(old: &DeviceCertificate, new: &DeviceCertificate) -> bool {
    old.identity != new.identity
        || old.device_key != new.device_key
        || old.install_id != new.install_id
        || old.capabilities != new.capabilities
        || (old.enrollment_signature.is_none() && new.enrollment_signature.is_some())
}

/// Keeps the certificate of a registration the account accepted.
pub(crate) fn keep(state: &AppState, certificate: &DeviceCertificate) {
    if let Some(old) = held(state) {
        if !replaces(&old, certificate) {
            return;
        }
    }
    let target = path(state);
    match serde_json::to_vec_pretty(certificate) {
        Ok(json) => {
            if let Err(e) = crate::vault::write_atomic(&target, &json) {
                log::warn!("[certificate] not kept: {}", e);
            }
        }
        Err(e) => log::warn!("[certificate] not kept: {}", e),
    }
}

/// The certificate this device holds for the unlocked identity, if it has
/// registered since certificates were kept. One that does not check out by
/// its own signatures (a damaged file) is not returned.
pub(crate) fn held(state: &AppState) -> Option<DeviceCertificate> {
    let bytes = std::fs::read(path(state)).ok()?;
    let certificate: DeviceCertificate = serde_json::from_slice(&bytes).ok()?;
    flowsta_certificates::check_certificate(&certificate, &flowsta_certificates::NoRecords).ok()?;
    Some(certificate)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flowsta_certificates::{verify, Claim, NoRecords, SignedBy};

    const IDENTITY: [u8; 32] = [7; 32];
    const DEVICE: [u8; 32] = [8; 32];
    const PHRASE: [u8; 32] = [9; 32];

    #[test]
    fn the_certificate_is_the_registration_statement_with_its_signature() {
        // The registration signs this exact text; the certificate must carry
        // the same one, or the account and a checker would disagree.
        let certificate = issue(&IDENTITY, &DEVICE, "0f8c2c1e", 1_790_000_000_000, None);
        let body = crate::device_registry::registration_body("agent", &IDENTITY, &DEVICE, "0f8c2c1e", 1_790_000_000_000, None);
        assert_eq!(
            body["identity_signature"].as_str().unwrap(),
            crate::key_derivation::base64_standard_encode(&certificate.identity_signature)
        );
        assert!(certificate.statement().starts_with(crate::device_registry::REGISTER_PREFIX));
        assert!(certificate.statement().ends_with(":0f8c2c1e:approve,login,read,sign:1790000000000"));
    }

    #[test]
    fn the_phrase_signs_the_same_statement() {
        let certificate = issue(&IDENTITY, &DEVICE, "0f8c2c1e", 1_790_000_000_000, Some(&PHRASE));
        let body = crate::device_registry::registration_body("agent", &IDENTITY, &DEVICE, "0f8c2c1e", 1_790_000_000_000, Some(&PHRASE));
        assert_eq!(
            body["enrollment_signature"].as_str().unwrap(),
            crate::key_derivation::base64_standard_encode(certificate.enrollment_signature.as_ref().unwrap())
        );
    }

    #[test]
    fn what_the_device_signs_checks_out_against_its_certificate() {
        let certificate = issue(&IDENTITY, &DEVICE, "0f8c2c1e", 1_790_000_000_000, None);
        let payload = b"flowsta-test:v1:something signed";
        let signature = crate::key_derivation::sign_with_device_seed(&DEVICE, payload);
        let verified = verify(
            &Claim {
                identity: &public_key_of_seed(&IDENTITY),
                signer: &public_key_of_seed(&DEVICE),
                payload,
                signature: &signature,
                certificate: Some(&certificate),
                needs: Capability::Sign,
                at_ms: 1_790_000_000_001,
            },
            &NoRecords,
        )
        .unwrap();
        assert_eq!(verified.by, SignedBy::Device);
        assert!(!verified.removal_checked, "nothing was looked up, and the answer says so");
    }

    #[test]
    fn a_later_registration_replaces_the_certificate_only_when_it_is_backed_by_more() {
        let first = issue(&IDENTITY, &DEVICE, "install", 1_000, None);
        let again = issue(&IDENTITY, &DEVICE, "install", 2_000, None);
        let with_phrase = issue(&IDENTITY, &DEVICE, "install", 3_000, Some(&PHRASE));
        let other_key = issue(&IDENTITY, &[5; 32], "install", 4_000, None);
        assert!(!replaces(&first, &again), "the first one stands: its time is when the device became one");
        assert!(replaces(&first, &with_phrase));
        assert!(!replaces(&with_phrase, &again), "never back to less");
        assert!(replaces(&with_phrase, &other_key), "the device was set up again with a new key");
    }
}
