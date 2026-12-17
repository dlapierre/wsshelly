use zeroize::Zeroizing;

use crate::error::AppError;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN,
};

/// Entropie applicative fixe : lie le chiffré à WSShelly (défense en profondeur).
const ENTROPY: &[u8] = b"WSShelly.v1.dpapi";

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 }
}

/// Copie le buffer alloué par DPAPI, l'efface puis le libère.
fn take_output(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    if out.pbData.is_null() || out.cbData == 0 {
        return Vec::new();
    }
    let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe {
        std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
        LocalFree(Some(HLOCAL(out.pbData as *mut core::ffi::c_void)));
    }
    bytes
}

/// Chiffre `plain` avec DPAPI, portée utilisateur Windows courant.
pub fn protect(plain: &str) -> Result<Vec<u8>, AppError> {
    let input = blob(plain.as_bytes());
    let entropy = blob(ENTROPY);
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &input,
            None::<&PCWSTR>,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
        .map_err(|e| AppError::Crypto(format!("CryptProtectData a échoué : {e}")))?;
    }
    Ok(take_output(out))
}

/// Déchiffre un blob produit par `protect` (même utilisateur Windows).
pub fn unprotect(encrypted: &[u8]) -> Result<Zeroizing<String>, AppError> {
    let input = blob(encrypted);
    let entropy = blob(ENTROPY);
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
        .map_err(|e| AppError::Crypto(format!("CryptUnprotectData a échoué : {e}")))?;
    }
    let bytes = Zeroizing::new(take_output(out));
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| AppError::Crypto("mot de passe déchiffré invalide".into()))?;
    Ok(Zeroizing::new(text.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protect_roundtrip_and_ciphertext_hides_plaintext() {
        let blob = protect("s3cret!").unwrap();
        assert_ne!(blob.as_slice(), b"s3cret!");
        assert!(!blob.windows(6).any(|w| w == b"s3cret"));
        assert_eq!(unprotect(&blob).unwrap().as_str(), "s3cret!");
    }

    #[test]
    fn protect_uses_fresh_randomness() {
        assert_ne!(protect("même valeur").unwrap(), protect("même valeur").unwrap());
    }

    #[test]
    fn unprotect_rejects_tampered_blob() {
        let mut blob = protect("x").unwrap();
        let last = blob.len() - 1;
        blob[last] ^= 0xff;
        assert!(matches!(unprotect(&blob), Err(AppError::Crypto(_))));
    }
}
