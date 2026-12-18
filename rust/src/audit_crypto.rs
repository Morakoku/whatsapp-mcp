//! audit_crypto - cifrado de la auditoría con DPAPI de usuario (Windows) y base64.
//!
//! Con `audit.encrypt: true` en wa-config.json cada línea de
//! `audit/whatsapp-mcp-audit.jsonl` se guarda como base64 de un blob DPAPI
//! (`CryptProtectData`): solo el mismo usuario de Windows puede descifrarla
//! (`CryptUnprotectData`). `wa_audit_tail` y `--audit-decrypt` la muestran en claro.

use std::path::Path;

/// DPAPI solo existe en Windows; en otras plataformas estas funciones fallan.
#[cfg(target_os = "windows")]
mod dpapi {
    use std::ffi::c_void;

    /// DATA_BLOB de la API Crypt* (cbData + puntero a los bytes).
    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    /// Nunca mostrar diálogos de DPAPI desde un servidor MCP.
    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x01;

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            data_in: *const DataBlob,
            data_descr: *const u16,
            entropy: *const DataBlob,
            reserved: *const c_void,
            prompt: *const c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            data_in: *const DataBlob,
            data_descr: *mut *mut u16,
            entropy: *const DataBlob,
            reserved: *const c_void,
            prompt: *const c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(mem: *mut c_void) -> *mut c_void;
    }

    /// Copia el blob de salida y libera la memoria que reservó DPAPI.
    fn take_blob(blob: DataBlob) -> Vec<u8> {
        let bytes = if blob.pb_data.is_null() || blob.cb_data == 0 {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(blob.pb_data, blob.cb_data as usize) }.to_vec()
        };
        if !blob.pb_data.is_null() {
            unsafe { LocalFree(blob.pb_data as *mut c_void) };
        }
        bytes
    }

    pub fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
        let input = DataBlob {
            cb_data: data.len() as u32,
            pb_data: data.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(format!(
                "CryptProtectData falló: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(take_blob(output))
    }

    pub fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
        let input = DataBlob {
            cb_data: data.len() as u32,
            pb_data: data.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let mut descr: *mut u16 = std::ptr::null_mut();
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                &mut descr,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if !descr.is_null() {
            unsafe { LocalFree(descr as *mut c_void) };
        }
        if ok == 0 {
            return Err(format!(
                "CryptUnprotectData falló: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(take_blob(output))
    }
}

#[cfg(not(target_os = "windows"))]
mod dpapi {
    pub fn protect(_data: &[u8]) -> Result<Vec<u8>, String> {
        Err("DPAPI solo está disponible en Windows.".to_string())
    }
    pub fn unprotect(_data: &[u8]) -> Result<Vec<u8>, String> {
        Err("DPAPI solo está disponible en Windows.".to_string())
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 estándar (RFC 4648) sin dependencias.
pub fn b64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            B64[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Decodifica base64 estándar; `None` si hay caracteres fuera del alfabeto.
pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let mut buf: u32 = 0;
    let mut bits = 0u32;
    for ch in s.bytes() {
        let v = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        buf = (buf << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Some(out)
}

/// Cifra una línea con DPAPI y la devuelve en base64.
pub fn encrypt_line(plain: &str) -> Result<String, String> {
    dpapi::protect(plain.as_bytes()).map(|blob| b64_encode(&blob))
}

/// Descifra una línea base64 + DPAPI del mismo usuario.
pub fn decrypt_line(line: &str) -> Result<String, String> {
    let blob =
        b64_decode(line.trim()).ok_or_else(|| "La línea no es base64 válido.".to_string())?;
    let plain = dpapi::unprotect(&blob)?;
    String::from_utf8(plain).map_err(|_| "El contenido descifrado no es UTF-8.".to_string())
}

/// Lee un archivo de auditoría mostrando cada línea descifrada cuando se puede
/// (las líneas viejas en claro se devuelven tal cual).
pub fn read_lines(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .map(|txt| {
            txt.lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| decrypt_line(l).unwrap_or_else(|_| l.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// Descifra la auditoría completa. Falla si una línea no es cifrada ni JSON en claro.
pub fn decrypt_file(path: &Path) -> Result<Vec<String>, String> {
    let txt = std::fs::read_to_string(path)
        .map_err(|e| format!("No se pudo leer {}: {e}", path.display()))?;
    let mut out = Vec::new();
    for (i, line) in txt.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        match decrypt_line(line) {
            Ok(plain) => out.push(plain),
            Err(e) => {
                if serde_json::from_str::<serde_json::Value>(line).is_ok() {
                    out.push(line.to_string());
                } else {
                    return Err(format!("Línea {}: {e}", i + 1));
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_file(tag: &str) -> std::path::PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!(
            "wa-audit-crypto-{}-{}-{}",
            tag,
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("audit.jsonl")
    }

    #[test]
    fn base64_ida_y_vuelta() {
        let cases: Vec<&[u8]> = vec![b"", b"a", b"ab", b"abc", &[0u8, 255, 128, 7]];
        for data in cases {
            let enc = b64_encode(data);
            assert_eq!(b64_decode(&enc), Some(data.to_vec()), "data: {data:?}");
        }
        assert_eq!(b64_encode(b"hola"), "aG9sYQ==");
        assert_eq!(b64_decode("no/base64!"), None);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn dpapi_cifra_y_descifra_para_el_usuario() {
        let plain = "{\"tool\":\"wa_send_text\",\"to\":\"3001112233\"}";
        let line = encrypt_line(plain).unwrap();
        assert_ne!(line, plain);
        assert!(!line.contains("3001112233"));
        assert_eq!(decrypt_line(&line).unwrap(), plain);

        // Un blob alterado ya no descifra.
        let mut altered = b64_decode(&line).unwrap();
        altered[0] ^= 0xFF;
        assert!(dpapi::unprotect(&altered).is_err());
        // Basura tampoco.
        assert!(decrypt_line("basura!!!").is_err());
        assert!(decrypt_line("AAAA").is_err());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn lineas_en_claro_o_cifradas_se_leen_y_descifran() {
        let file = temp_file("read");
        let enc = encrypt_line("{\"b\":2}").unwrap();
        std::fs::write(&file, format!("{{\"a\":1}}\n{enc}\n")).unwrap();

        assert_eq!(read_lines(&file), vec!["{\"a\":1}", "{\"b\":2}"]);
        assert_eq!(decrypt_file(&file).unwrap(), vec!["{\"a\":1}", "{\"b\":2}"]);

        std::fs::write(&file, "ni-json-ni-cifrado").unwrap();
        assert!(decrypt_file(&file).is_err());
        assert_eq!(read_lines(&file), vec!["ni-json-ni-cifrado"]);

        std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }
}
