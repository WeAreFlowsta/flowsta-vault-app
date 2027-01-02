//! This device's certificate: the identity's signed statement that this
//! device's key is one of its devices and what the device may do. It is the
//! registration statement the device already signs when it registers, kept
//! with its signatures so the device can show it beside a signature and
//! anyone can check the two without asking a server (the checker is the
//! `flowsta-certificates` crate).
//!
//! Kept beside the identity's files. Nothing in it is secret: two public
//! keys, an opaque install id, what the device may do, a time and
//! signatures. It is shown to whoever the person signs in to or signs for,
//! and it is published in one place: inside a seal this device writes on
//! the public signing network (`seals`), where every peer checks it.
//!
//! One is kept per device. A later registration replaces it only when the
//! new one is backed by more: the recovery phrase's signature, which is what
//! an identity with an enrollment key in force requires.
//!
//! A device added with a code carries the approval of the device that added
//! it: that device's own certificate travels in the pairing with its
//! signature. When the approving device holds no certificate yet (an older
//! Vault), the new device's certificate is signed by the identity alone, and
//! is replaced by a backed one when the phrase is next typed on it.

use crate::commands::AppState;
use crate::key_derivation::public_key_of_seed;
use flowsta_certificates::{Capability, DeviceCertificate};

/// What a Vault device may do: the same four the registration names.
const VAULT_CAPABILITIES: [Capability; 4] = [Capability::Approve, Capability::Login, Capability::Read, Capability::Sign];

fn path(state: &AppState) -> std::path::PathBuf {
    state.identity_root().join(crate::paths::DEVICE_CERTIFICATE)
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

/// The certificate with the approval of the device that added this one, when
/// that device sent its own certificate and its signature is over this
/// certificate's statement. Otherwise the certificate as it is.
pub(crate) fn with_approval(certificate: DeviceCertificate, approval: &crate::device_registry::Approval) -> DeviceCertificate {
    let (Some(approver), Ok(signature)) = (
        approval.approver_certificate.clone(),
        crate::commands::base64_standard_decode(&approval.approver_signature),
    ) else {
        return certificate;
    };
    let mut approved = certificate.clone();
    approved.approval = Some(Box::new(flowsta_certificates::Approval { certificate: approver, signature }));
    // Kept only if it holds: a certificate with a bad approval is refused by
    // every checker, where the plain one is not.
    match flowsta_certificates::check_certificate(&approved, &flowsta_certificates::NoRecords) {
        Ok(_) => approved,
        Err(e) => {
            log::warn!("[certificate] the approval was not attached: {}", e);
            certificate
        }
    }
}

/// Whether `new` should take the place of `old`: always when `old` is for
/// another key or install (the device was set up again), otherwise only when
/// `new` is backed by more: the recovery phrase's signature, a device's
/// approval where `old` had neither, or an approval the phrase stands
/// behind where it stood behind nothing of `old`.
fn replaces(old: &DeviceCertificate, new: &DeviceCertificate) -> bool {
    old.identity != new.identity
        || old.device_key != new.device_key
        || old.install_id != new.install_id
        || old.capabilities != new.capabilities
        || (old.enrollment_signature.is_none() && new.enrollment_signature.is_some())
        || (old.enrollment_signature.is_none() && old.approval.is_none() && new.approval.is_some())
        || (!crate::phrase_keys::vouched(old) && crate::phrase_keys::vouched(new))
}

/// The first device of an identity writes its own certificate: it holds
/// the identity's key (and, fresh from the phrase, the enrollment key), so
/// it signs agreements, team changes and seals from its first minute,
/// with Flowsta's service reached or not. The registration that follows
/// keeps the account's copy. A device added to an identity never does
/// this: its certificate comes with the approval or the phrase it was
/// added by.
pub(crate) fn write_for_first_device(state: &AppState) {
    write_own(state, true, None);
}

/// An install that ran as the identity's key and was just given a key of
/// its own: it holds the identity's key too, and writes its certificate
/// the same way (with the enrollment key when the phrase was typed for
/// the move, or this session holds it).
pub(crate) fn write_for_moved_device(state: &AppState, enrollment_seed: Option<&[u8; 32]>) {
    write_own(state, false, enrollment_seed);
}

fn write_own(state: &AppState, first_only: bool, enrollment_seed: Option<&[u8; 32]>) {
    let seeds = {
        let config = state.vault_config.lock().unwrap();
        config.as_ref().filter(|cfg| !(first_only && cfg.joined_existing)).and_then(|cfg| Some((<[u8; 32]>::try_from(cfg.device_seed.as_deref()?).ok()?, cfg.conductor_seed.as_deref().and_then(|seed| <[u8; 32]>::try_from(seed).ok())?)))
    };
    let (Some((identity_seed, device_seed)), Some(install_id)) = (seeds, crate::paths::install_id(&state.data_dir)) else { return };
    // One already held for this identity and this device's key stands;
    // one left in the folder by anything else does not count.
    let (identity, device) = (public_key_of_seed(&identity_seed), public_key_of_seed(&device_seed));
    if held(state).is_some_and(|have| have.identity == identity && have.device_key == device) {
        return;
    }
    let issued_at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let enrollment = enrollment_seed.copied().or_else(crate::device_registry::enrollment_seed);
    if let Some(seed) = enrollment.as_ref() {
        crate::phrase_keys::keep_own(&state.identity_root(), &public_key_of_seed(seed));
    }
    keep(state, &issue(&identity_seed, &device_seed, &install_id, issued_at, enrollment.as_ref()));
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
    fn a_device_added_with_a_code_carries_the_approval_of_the_device_that_added_it() {
        const NEW: [u8; 32] = [6; 32];
        let approver = issue(&IDENTITY, &DEVICE, "old-install", 1_000, Some(&PHRASE));
        let mut approval = crate::device_registry::approve_device(&public_key_of_seed(&IDENTITY), &DEVICE, &public_key_of_seed(&NEW), "new-install", 2_000);
        approval.approver_certificate = Some(approver.clone());
        let plain = issue(&IDENTITY, &NEW, "new-install", 2_000, None);
        let approved = with_approval(plain.clone(), &approval);
        assert_eq!(approved.approval.as_ref().unwrap().certificate, approver);
        assert!(flowsta_certificates::check_certificate(&approved, &NoRecords).is_ok());
        assert!(replaces(&plain, &approved));
        // Approved by a device no phrase stands behind, then by one it does: the second counts, and stays.
        let unvouched = flowsta_certificates::DeviceCertificate { enrollment_signature: None, ..approver.clone() };
        let weak = flowsta_certificates::DeviceCertificate { approval: Some(Box::new(flowsta_certificates::Approval { certificate: unvouched, ..*approved.approval.clone().unwrap() })), ..plain.clone() };
        assert!(replaces(&weak, &approved) && !replaces(&approved, &weak) && !replaces(&weak, &weak));

        // An approval signed for another time or install does not attach.
        let other = issue(&IDENTITY, &NEW, "new-install", 2_001, None);
        assert!(with_approval(other, &approval).approval.is_none());
        // Nor one from a device that sent no certificate (an older Vault).
        approval.approver_certificate = None;
        assert!(with_approval(plain, &approval).approval.is_none());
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
