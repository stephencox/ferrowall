#[test]
fn version_flag_prints_name_and_version() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ferrowall"))
        .arg("--version")
        .output()
        .expect("run ferrowall");
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        format!("ferrowall {}", env!("CARGO_PKG_VERSION"))
    );
}
