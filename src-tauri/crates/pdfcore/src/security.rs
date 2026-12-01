//! Password protection (AES-256) and permissions.

use anyhow::{anyhow, bail, Result};
use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{Document, EncryptionState, EncryptionVersion, Permissions};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Security {
    /// password needed to open the file (empty: anyone can open it)
    pub user_password: String,
    /// password for changing security / permissions (empty: same as the open password or random)
    pub owner_password: String,
    pub allow_print: bool,
    pub allow_copy: bool,
    pub allow_modify: bool,
    pub allow_annotate: bool,
    pub allow_fill: bool,
    pub allow_assemble: bool,
}

impl Security {
    pub fn permissions(&self) -> Permissions {
        let mut p = Permissions::COPYABLE_FOR_ACCESSIBILITY;
        if self.allow_print {
            p |= Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY;
        }
        if self.allow_copy {
            p |= Permissions::COPYABLE;
        }
        if self.allow_modify {
            p |= Permissions::MODIFIABLE;
        }
        if self.allow_annotate {
            p |= Permissions::ANNOTABLE;
        }
        if self.allow_fill {
            p |= Permissions::FILLABLE;
        }
        if self.allow_assemble {
            p |= Permissions::ASSEMBLABLE;
        }
        p
    }

    pub fn restricts(&self) -> bool {
        !(self.allow_print && self.allow_copy && self.allow_modify && self.allow_annotate && self.allow_fill && self.allow_assemble)
    }
}

fn random_bytes(n: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(n + 16);
    while v.len() < n {
        v.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    }
    v.truncate(n);
    v
}

/// Encrypt (a copy of) the document and serialize it. Object streams are not used for encrypted files.
pub fn encrypted_bytes(lo: &Document, s: &Security) -> Result<Vec<u8>> {
    if s.user_password.is_empty() && s.owner_password.is_empty() && !s.restricts() {
        bail!("암호나 제한할 권한을 하나 이상 지정하세요");
    }
    let mut doc = lo.clone();
    if doc.version.as_str() < "1.7" {
        doc.version = "1.7".into();
    }
    // the /ID entry is part of the key derivation of older handlers; make sure it exists
    if doc.trailer.get(b"ID").is_err() {
        let id = lopdf::Object::String(random_bytes(16), lopdf::StringFormat::Hexadecimal);
        doc.trailer.set("ID", lopdf::Object::Array(vec![id.clone(), id]));
    }
    let owner = if s.owner_password.is_empty() {
        if s.user_password.is_empty() { hex(&random_bytes(16)) } else { s.user_password.clone() }
    } else {
        s.owner_password.clone()
    };
    let key = random_bytes(32);
    let cf: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), cf)]),
        file_encryption_key: &key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: &owner,
        user_password: &s.user_password,
        permissions: s.permissions(),
    })
    .map_err(|e| anyhow!("암호화 설정 오류: {e}"))?;
    doc.encrypt(&state).map_err(|e| anyhow!("암호화 실패: {e}"))?;
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(|e| anyhow!("저장 실패: {e}"))?;
    Ok(out)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
