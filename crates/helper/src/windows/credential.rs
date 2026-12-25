//! The Garmin key lies in Windows' Credential Manager, which encrypts it for this
//! Windows account. The person can see and remove the entry there.

use salus_link::Trouble;
use windows::{
    core::{w, Error, HRESULT, PCWSTR, PWSTR},
    Win32::{
        Foundation::ERROR_NOT_FOUND,
        Security::Credentials::{
            CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW,
            CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
        },
    },
};
use zeroize::Zeroizing;

const NAME: PCWSTR = w!("Salus: Garmin personal key");

fn trouble(e: Error) -> Trouble {
    if e.code() == HRESULT::from_win32(ERROR_NOT_FOUND.0) {
        Trouble::NoKey
    } else {
        Trouble::Failed
    }
}

pub fn keep(key: &str) -> Result<(), Trouble> {
    if key.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return Err(Trouble::KeyRejected);
    }
    let mut key = Zeroizing::new(key.as_bytes().to_vec());
    let entry = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        // Windows only reads it.
        TargetName: PWSTR(NAME.0.cast_mut()),
        CredentialBlobSize: key.len() as u32,
        CredentialBlob: key.as_mut_ptr(),
        // Stays on this PC, also when the account roams.
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&entry, 0) }.map_err(trouble)
}

pub fn read() -> Result<Zeroizing<String>, Trouble> {
    unsafe {
        let mut entry = std::ptr::null_mut();
        CredReadW(NAME, CRED_TYPE_GENERIC, None, &mut entry).map_err(trouble)?;
        let (from, size) = (
            (*entry).CredentialBlob,
            (*entry).CredentialBlobSize as usize,
        );
        let bytes = if from.is_null() {
            vec![]
        } else {
            std::slice::from_raw_parts(from, size).to_vec()
        };
        CredFree(entry.cast());
        String::from_utf8(bytes)
            .map(Zeroizing::new)
            .map_err(|_| Trouble::NoKey)
    }
}

pub fn forget() -> Result<(), Trouble> {
    match unsafe { CredDeleteW(NAME, CRED_TYPE_GENERIC, None) }.map_err(trouble) {
        // Gone is what was asked for.
        Err(Trouble::NoKey) => Ok(()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_and_forgets_a_key() {
        keep("made-up-key-1").unwrap();
        keep("made-up-key-2").unwrap();
        assert_eq!(read().unwrap().as_str(), "made-up-key-2");
        forget().unwrap();
        assert_eq!(read().err(), Some(Trouble::NoKey));
        assert_eq!(forget(), Ok(()));
    }
}
