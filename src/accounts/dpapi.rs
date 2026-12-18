use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    pub fn protect(plain: &[u8]) -> Result<Vec<u8>, String> {
        let mut input = DataBlob {
            cb_data: plain.len() as u32,
            pb_data: if plain.is_empty() {
                ptr::null_mut()
            } else {
                plain.as_ptr() as *mut u8
            },
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };

        let ok = unsafe {
            CryptProtectData(
                &mut input,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(format!(
                "DPAPI CryptProtectData 失敗 (OS error {})",
                std::io::Error::last_os_error()
            ));
        }

        let bytes = unsafe {
            let slice = if output.pb_data.is_null() || output.cb_data == 0 {
                &[]
            } else {
                std::slice::from_raw_parts(output.pb_data, output.cb_data as usize)
            };
            let v = slice.to_vec();
            if !output.pb_data.is_null() {
                LocalFree(output.pb_data as *mut c_void);
            }
            v
        };
        Ok(bytes)
    }

    pub fn unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
        if cipher.is_empty() {
            return Ok(Vec::new());
        }
        let mut input = DataBlob {
            cb_data: cipher.len() as u32,
            pb_data: cipher.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };

        let ok = unsafe {
            CryptUnprotectData(
                &mut input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(format!(
                "DPAPI CryptUnprotectData 失敗 (OS error {})",
                std::io::Error::last_os_error()
            ));
        }

        let bytes = unsafe {
            let slice = if output.pb_data.is_null() || output.cb_data == 0 {
                &[]
            } else {
                std::slice::from_raw_parts(output.pb_data, output.cb_data as usize)
            };
            let v = slice.to_vec();
            if !output.pb_data.is_null() {
                LocalFree(output.pb_data as *mut c_void);
            }
            v
        };
        Ok(bytes)
    }
}

#[cfg(not(windows))]
mod win32 {
    pub fn protect(plain: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plain.to_vec())
    }

    pub fn unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
        Ok(cipher.to_vec())
    }
}

pub fn protect_bytes(plain: &[u8]) -> Result<Vec<u8>, String> {
    win32::protect(plain)
}

pub fn unprotect_bytes(cipher: &[u8]) -> Result<Vec<u8>, String> {
    win32::unprotect(cipher)
}

pub fn protect_string_b64(plain: &str) -> Result<String, String> {
    let encrypted = protect_bytes(plain.as_bytes())?;
    Ok(BASE64.encode(encrypted))
}

pub fn unprotect_string_b64(b64: &str) -> Result<String, String> {
    if b64.trim().is_empty() {
        return Ok(String::new());
    }
    let raw = BASE64
        .decode(b64.trim())
        .map_err(|e| format!("Base64 解碼失敗: {e}"))?;
    let decrypted = unprotect_bytes(&raw)?;
    String::from_utf8(decrypted).map_err(|e| format!("UTF-8 解碼失敗: {e}"))
}
