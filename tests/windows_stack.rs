//! The main thread renders drawings when a project is opened or a file is
//! imported. usvg walks `<use>` chains recursively up to its node limit;
//! with Windows' default of 1 MB a chain of 300 links in a 15 KB file
//! overflowed the stack and ended the application (audit 1.0.4, H1).
//! build.rs therefore gives the programs 16 MB.

/// Stack the program reserves for its main thread, from the PE header.
#[cfg(windows)]
fn stack_reserve(exe: &str) -> u64 {
    let bytes = std::fs::read(exe).expect("program readable");
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let pe = word(0x3c) as usize;
    assert_eq!(&bytes[pe..pe + 4], b"PE\0\0", "PE signature");
    let optional = pe + 4 + 20;
    match u16::from_le_bytes([bytes[optional], bytes[optional + 1]]) {
        // PE32+: SizeOfStackReserve is a u64 at offset 72.
        0x20b => u64::from_le_bytes(bytes[optional + 72..optional + 80].try_into().unwrap()),
        // PE32: a u32 at offset 72.
        _ => u64::from(word(optional + 72)),
    }
}

#[cfg(windows)]
#[test]
fn the_programs_reserve_16_mb_of_stack() {
    for exe in [
        env!("CARGO_BIN_EXE_visicutr"),
        env!("CARGO_BIN_EXE_visicutr-cameraserver"),
    ] {
        assert!(stack_reserve(exe) >= 16 * 1024 * 1024, "{exe}");
    }
}

/// A chain of `<use>` links up to usvg's limit renders in a thread with the
/// stack the programs reserve, without overflowing it.
#[test]
fn a_long_use_chain_fits_the_main_thread_stack() {
    let mut svg = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10mm" height="10mm" viewBox="0 0 10 10"><defs><rect id="u0" width="1" height="1"/>"#,
    );
    for i in 1..2000 {
        svg += &format!(r##"<use id="u{i}" xlink:href="#u{}"/>"##, i - 1);
    }
    svg += r##"</defs><use xlink:href="#u1999"/></svg>"##;
    let result = std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(move || visicut_core::svg::render(&svg).is_ok())
        .unwrap()
        .join();
    // Rendered or refused: what counts is that the thread did not overflow.
    assert!(result.is_ok());
}
