//! `uniffi-bindgen` built from the same locked UniFFI version as the mobile
//! library, so the generated Swift and Kotlin match the library's scaffolding
//! (D327). Run it through `mobile/scripts/`.

fn main() {
    uniffi::uniffi_bindgen_main()
}
