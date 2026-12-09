// SPDX-License-Identifier: MIT OR Apache-2.0
fn main() {
    // macOS needs the Python symbols left unresolved at link time.
    pyo3_build_config::add_extension_module_link_args();
}
