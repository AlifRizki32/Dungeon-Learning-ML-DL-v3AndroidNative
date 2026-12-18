//! Build script: siapkan semua aset font `.ttf` ke `OUT_DIR` untuk dibundel
//! offline ke dalam `.so`/APK lewat `include_bytes!`.
//!
//! - `PressStart2P-Regular.ttf.b64` dan `VT323-Regular.ttf.b64` (SIL OFL 1.1)
//!   tetap disimpan sebagai base64 agar riwayat repo tidak berubah, lalu
//!   didekode ke `OUT_DIR`.
//! - `PlusJakartaSans-Regular.ttf` (SIL OFL 1.1, font baca nyaman) dan
//!   `DejaVuSansMono.ttf` (lisensi Bitstream Vera/DejaVu, fallback 100%
//!   simbol matematika/Yunani/sub-superskrip + blok kode monospace) disalin
//!   langsung ke `OUT_DIR`.

use std::path::Path;

use base64::Engine as _;

const B64_FONTS: [(&str, &str); 2] = [
    (
        "assets/fonts/PressStart2P-Regular.ttf.b64",
        "PressStart2P-Regular.ttf",
    ),
    ("assets/fonts/VT323-Regular.ttf.b64", "VT323-Regular.ttf"),
];

const RAW_TTF_FONTS: [(&str, &str); 2] = [
    (
        "assets/fonts/PlusJakartaSans-Regular.ttf",
        "PlusJakartaSans-Regular.ttf",
    ),
    ("assets/fonts/DejaVuSansMono.ttf", "DejaVuSansMono.ttf"),
];

fn verify_sfnt_header(bytes: &[u8], name: &str) {
    assert!(
        bytes.len() >= 12,
        "build.rs: berkas font {name} terlalu kecil ({} byte)",
        bytes.len()
    );
    let magic = &bytes[..4];
    let valid = matches!(
        magic,
        [0x00, 0x01, 0x00, 0x00] | b"OTTO" | b"true" | b"typ1"
    );
    assert!(
        valid,
        "build.rs: header font {name} tidak valid ({magic:02X?})"
    );
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR tidak disetel cargo");
    let out_path = Path::new(&out_dir);

    for (b64_path, ttf_name) in B64_FONTS {
        let encoded = std::fs::read_to_string(b64_path)
            .unwrap_or_else(|e| panic!("build.rs: gagal membaca {b64_path}: {e}"));
        let compact: String = encoded.chars().filter(|c| !c.is_whitespace()).collect();
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(compact.as_bytes())
            .unwrap_or_else(|e| panic!("build.rs: gagal decode base64 {b64_path}: {e}"));
        verify_sfnt_header(&decoded, ttf_name);
        std::fs::write(out_path.join(ttf_name), decoded)
            .unwrap_or_else(|e| panic!("build.rs: gagal menulis {ttf_name}: {e}"));
        println!("cargo:rerun-if-changed={b64_path}");
    }

    for (src_path, ttf_name) in RAW_TTF_FONTS {
        let bytes = std::fs::read(src_path)
            .unwrap_or_else(|e| panic!("build.rs: gagal membaca {src_path}: {e}"));
        verify_sfnt_header(&bytes, ttf_name);
        std::fs::write(out_path.join(ttf_name), bytes)
            .unwrap_or_else(|e| panic!("build.rs: gagal menulis {ttf_name}: {e}"));
        println!("cargo:rerun-if-changed={src_path}");
    }
}
