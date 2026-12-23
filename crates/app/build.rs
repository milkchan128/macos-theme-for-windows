//! 아이콘, 버전 정보, 매니페스트를 실행 파일에 넣는다.
fn main() {
    println!("cargo:rerun-if-changed=../../assets/app.ico");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("../../assets/app.ico")
        .set("CompanyName", "MLKC-STUDIO")
        .set("ProductName", "macos-theme-for-windows")
        .set("FileDescription", "macos-theme-for-windows")
        .set("LegalCopyright", "MIT License, MLKC-STUDIO")
        .set("OriginalFilename", "macos-theme.exe")
        .set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
</assembly>"#,
        );
    r.compile().expect("리소스 컴파일");
}
