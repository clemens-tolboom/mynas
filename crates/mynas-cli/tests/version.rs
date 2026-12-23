use std::process::Command;

#[test]
fn reports_each_package_version_and_the_linked_library() {
    let output = Command::new(env!("CARGO_BIN_EXE_mynas"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let pin = mynas_core::LIBRCLONE_PIN;
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!(
            "mynas-cli {}\nmynas-core {}\nlibrclone {pin} (pinned {pin})\n",
            env!("CARGO_PKG_VERSION"),
            mynas_core::VERSION,
        )
    );
}
