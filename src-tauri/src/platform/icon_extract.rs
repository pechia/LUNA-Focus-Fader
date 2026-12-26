//! Executable icon extraction (Win32 `SHGetFileInfoW`) with zero-dependency PNG
//! encoding and in-memory cache keyed by executable path.

use std::collections::HashMap;
use std::sync::Mutex;

/// Caches `exe_path -> Option<data:image/png;base64,...>` to keep UI updates fast
/// and avoid repeated Win32 shell/GDI calls.
#[derive(Default)]
pub struct IconCache {
    entries: Mutex<HashMap<String, Option<String>>>,
}

impl IconCache {
    pub fn get_or_extract(&self, exe_path: &str) -> Option<String> {
        if exe_path.trim().is_empty() {
            return None;
        }
        if let Ok(guard) = self.entries.lock() {
            if let Some(cached) = guard.get(exe_path) {
                return cached.clone();
            }
        }
        let extracted = extract_icon_data_url(exe_path);
        if let Ok(mut guard) = self.entries.lock() {
            if guard.len() > 256 {
                guard.clear();
            }
            guard.insert(exe_path.to_string(), extracted.clone());
        }
        extracted
    }
}

#[cfg(windows)]
fn extract_icon_data_url(exe_path: &str) -> Option<String> {
    use std::ffi::OsStr;
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC, HGDIOBJ,
    };
    use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    let wide: Vec<u16> = OsStr::new(exe_path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let mut shfi: SHFILEINFOW = zeroed();
        let ok = SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if ok == 0 || shfi.hIcon.is_invalid() {
            return None;
        }

        let hicon = shfi.hIcon;
        let mut icon_info: ICONINFO = zeroed();
        let got_info = GetIconInfo(hicon, &mut icon_info).is_ok();
        let _ = DestroyIcon(hicon);
        if !got_info {
            return None;
        }

        let mut result = None;
        if !icon_info.hbmColor.is_invalid() {
            let mut bmp: BITMAP = zeroed();
            if GetObjectW(
                HGDIOBJ::from(icon_info.hbmColor),
                size_of::<BITMAP>() as i32,
                Some(&mut bmp as *mut BITMAP as *mut _),
            ) != 0
            {
                let width = bmp.bmWidth.max(0) as u32;
                let height = bmp.bmHeight.max(0) as u32;
                if width > 0 && height > 0 && width <= 256 && height <= 256 {
                    let hdc = CreateCompatibleDC(None);
                    if !hdc.is_invalid() {
                        let mut bmi: BITMAPINFO = zeroed();
                        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                        bmi.bmiHeader.biWidth = width as i32;
                        // Negative height requests top-down DIB directly.
                        bmi.bmiHeader.biHeight = -(height as i32);
                        bmi.bmiHeader.biPlanes = 1;
                        bmi.bmiHeader.biBitCount = 32;
                        bmi.bmiHeader.biCompression = BI_RGB.0;

                        let mut pixels = vec![0u8; (width * height * 4) as usize];
                        let scanlines = GetDIBits(
                            HDC::from(hdc),
                            icon_info.hbmColor,
                            0,
                            height,
                            Some(pixels.as_mut_ptr() as *mut _),
                            &mut bmi,
                            DIB_RGB_COLORS,
                        );
                        let _ = DeleteDC(hdc);

                        if scanlines > 0 {
                            // Convert BGRA -> RGBA and handle icons without alpha channel.
                            let mut has_any_alpha = false;
                            for chunk in pixels.chunks_exact_mut(4) {
                                chunk.swap(0, 2);
                                if chunk[3] != 0 {
                                    has_any_alpha = true;
                                }
                            }
                            if !has_any_alpha {
                                for chunk in pixels.chunks_exact_mut(4) {
                                    chunk[3] = 255;
                                }
                            }
                            let png = encode_rgba_png(width, height, &pixels);
                            result = Some(format!(
                                "data:image/png;base64,{}",
                                base64_encode(&png)
                            ));
                        }
                    }
                }
            }
        }

        if !icon_info.hbmColor.is_invalid() {
            let _ = DeleteObject(icon_info.hbmColor);
        }
        if !icon_info.hbmMask.is_invalid() {
            let _ = DeleteObject(icon_info.hbmMask);
        }
        result
    }
}

#[cfg(not(windows))]
fn extract_icon_data_url(_exe_path: &str) -> Option<String> {
    None
}

/// Minimal dependency-free RGBA PNG encoder (zlib stored blocks) for 32x32 icons.
#[allow(dead_code)]
fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len() + 128);
    // PNG signature
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    // IHDR
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // RGBA
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_png_chunk(&mut out, b"IHDR", &ihdr);

    // Raw filtered scanlines (filter type 0 = None per row)
    let stride = (width as usize) * 4;
    let mut raw = Vec::with_capacity((stride + 1) * (height as usize));
    for y in 0..(height as usize) {
        raw.push(0);
        let start = y * stride;
        raw.extend_from_slice(&rgba[start..start + stride]);
    }

    // Wrap raw scanlines in valid zlib stream using uncompressed stored DEFLATE blocks
    let mut zlib = Vec::with_capacity(raw.len() + 32);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut offset = 0usize;
    while offset < raw.len() {
        let remaining = raw.len() - offset;
        let block_len = remaining.min(65535);
        let is_final = offset + block_len >= raw.len();
        zlib.push(if is_final { 0x01 } else { 0x00 });
        let len16 = block_len as u16;
        let nlen16 = !len16;
        zlib.extend_from_slice(&len16.to_le_bytes());
        zlib.extend_from_slice(&nlen16.to_le_bytes());
        zlib.extend_from_slice(&raw[offset..offset + block_len]);
        offset += block_len;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    write_png_chunk(&mut out, b"IDAT", &zlib);
    write_png_chunk(&mut out, b"IEND", &[]);
    out
}

#[allow(dead_code)]
fn write_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(chunk_type);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

#[allow(dead_code)]
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

#[allow(dead_code)]
fn adler32(bytes: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in bytes {
        a = (a + byte as u32) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

#[allow(dead_code)]
fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i] as u32;
        let b1 = if i + 1 < input.len() {
            input[i + 1] as u32
        } else {
            0
        };
        let b2 = if i + 2 < input.len() {
            input[i + 2] as u32
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if i + 1 < input.len() {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < input.len() {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}
