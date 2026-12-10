use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackageSignature {
    pub algorithm: String,
    pub catalog_version: String,
    pub manifest_sha256: String,
    pub model_sha256: String,
    pub hmac_sha256: String,
}

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

pub fn sign_package(
    secret: &[u8],
    catalog_version: &str,
    manifest_bytes: &[u8],
    model_bytes: &[u8],
) -> PackageSignature {
    let manifest_sha256 = sha256_hex(manifest_bytes);
    let model_sha256 = sha256_hex(model_bytes);

    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC key length valid");
    mac.update(catalog_version.as_bytes());
    mac.update(b":");
    mac.update(manifest_sha256.as_bytes());
    mac.update(b":");
    mac.update(model_sha256.as_bytes());
    let sig_bytes = mac.finalize().into_bytes();

    PackageSignature {
        algorithm: "HMAC-SHA256".to_string(),
        catalog_version: catalog_version.to_string(),
        manifest_sha256,
        model_sha256,
        hmac_sha256: hex::encode(sig_bytes),
    }
}

pub fn verify_package(
    secret: &[u8],
    sig: &PackageSignature,
    manifest_bytes: &[u8],
    model_bytes: &[u8],
) -> bool {
    let expected = sign_package(secret, &sig.catalog_version, manifest_bytes, model_bytes);
    expected == *sig
}
