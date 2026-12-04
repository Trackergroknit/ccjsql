// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Candel");
        res.set(
            "FileDescription",
            "Candel — Native Rust Trading & AI Charting Terminal",
        );
        res.set(
            "LegalCopyright",
            "Copyright (C) 2026 MahanYTT (AGPL-3.0-or-later)",
        );
        let _ = res.compile();
    }
}
