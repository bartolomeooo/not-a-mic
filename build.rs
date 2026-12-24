use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=driver");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out = std::env::var("OUT_DIR").unwrap();
    let bundle = Path::new(&out).join("NotAMic.driver");
    let _ = std::fs::remove_dir_all(&bundle);
    std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
    std::fs::copy("driver/Info.plist", bundle.join("Contents/Info.plist")).unwrap();

    run(Command::new("xcrun")
        .args(["clang", "-bundle", "-O2", "-w", "-arch", "arm64", "-arch", "x86_64"])
        .args(["-mmacosx-version-min=11.0", "driver/BlackHole.c"])
        .args(["-framework", "CoreAudio", "-framework", "CoreFoundation"])
        .args(["-framework", "Accelerate"])
        .args([
            "-DkDriver_Name=\"NotAMic\"",
            "-DkPlugIn_BundleID=\"io.github.not-a-mic.driver\"",
            "-DkHas_Driver_Name_Format=false",
            "-DkDevice_Name=\"Not a Mic\"",
            "-DkDevice2_Name=\"Not a Mic Playback\"",
            "-DkManufacturer_Name=\"Not a Mic\"",
            "-DkDevice_HasInput=true",
            "-DkDevice_HasOutput=false",
            "-DkDevice2_HasInput=false",
            "-DkDevice2_HasOutput=true",
            "-DkDevice2_IsHidden=true",
            "-DkCanBeDefaultSystemDevice=false",
            "-DkEnableVolumeControl=false",
            "-DkSampleRates=48000",
        ])
        .arg("-o")
        .arg(bundle.join("Contents/MacOS/NotAMic")));

    println!("cargo:rerun-if-env-changed=NOT_A_MIC_SIGN_IDENTITY");
    let identity = std::env::var("NOT_A_MIC_SIGN_IDENTITY").unwrap_or_else(|_| "-".into());
    run(Command::new("codesign").args(["--force", "--sign", &identity]).arg(&bundle));
}

fn run(command: &mut Command) {
    let status = command.status().unwrap_or_else(|e| panic!("cannot run {command:?}: {e}"));
    assert!(status.success(), "{command:?} failed");
}
