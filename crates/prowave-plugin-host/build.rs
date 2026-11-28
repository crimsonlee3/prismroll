//! Builds the tiny CLAP plug-in the tests load, so the C ABI is exercised for real.
//!
//! `cc` only builds static libraries now, and a CLAP plug-in is a shared object, so this
//! invokes the platform compiler directly: clang's `-dynamiclib` on macOS, `-shared -fPIC` on
//! Linux, and `cl /LD` on MSVC. The resulting path is passed to the tests.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=tests/fixture.c");
    build_au_fixture();
    println!("cargo:rerun-if-changed=tests/fixture.c");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let host = std::env::var("HOST").unwrap_or_default();
    let target = std::env::var("TARGET").unwrap_or_default();
    if host != target {
        // A fixture for the host cannot be loaded by tests for another target; skip it.
        println!("cargo:warning=cross-compiling: the CLAP ABI fixture is skipped");
        return;
    }
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let source = Path::new("tests/fixture.c");
    let library = if os == "windows" {
        out.join("clap_fixture.dll")
    } else if os == "macos" {
        out.join("libclap_fixture.dylib")
    } else {
        out.join("libclap_fixture.so")
    };

    let mut command = if os == "windows" && env == "msvc" {
        let mut command = Command::new(std::env::var("CC").unwrap_or_else(|_| "cl".to_string()));
        command
            .arg("/nologo")
            .arg("/LD")
            .arg("/O2")
            .arg(format!("/Fo{}", out.join("fixture.obj").display()))
            .arg(format!("/Fe{}", library.display()))
            .arg(source);
        command
    } else {
        let mut command = Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".to_string()));
        if os == "macos" {
            command.arg("-dynamiclib");
        } else {
            command.arg("-shared").arg("-fPIC");
        }
        command.arg("-O2").arg("-o").arg(&library).arg(source);
        command
    };
    match command.status() {
        Ok(status) if status.success() => {
            println!("cargo:rustc-env=CLAP_FIXTURE={}", library.display());
        }
        Ok(status) => {
            // The compiler is there but the fixture did not build: this is a real failure.
            panic!("the C fixture did not build: {status}");
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            // A build without a C toolchain is fine; the ABI test is skipped.
            println!(
                "cargo:warning=no C compiler for the CLAP test fixture; ABI tests are skipped"
            );
        }
        Err(error) => panic!("cannot run the C compiler: {error}"),
    }
}

/// Builds the AUv2 fixture as a `.component`, for the macOS test that hosts a real Audio Unit
/// and survives one that aborts while processing. The C++ scaffolding (`AUBase`,
/// `AUEffectBase`, the dispatch tables) is not in the Command Line Tools SDK, so it is vendored
/// under `tests/AudioUnitSDK` (Apache-2.0; see its README). A machine with no `clang++` skips
/// the test with a warning rather than failing the build, like the CLAP fixture.
fn build_au_fixture() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    if std::env::var("HOST").ok() != std::env::var("TARGET").ok() {
        // The fixture would be built for the host but loaded by a target's tests.
        return;
    }
    for path in [
        "tests/fixture_au.cpp",
        "tests/AudioUnitSDK/include",
        "tests/AudioUnitSDK/src",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let bundle = out.join("ProWaveAuFixture.component");
    let macos = bundle.join("Contents").join("MacOS");
    if let Err(error) = std::fs::create_dir_all(&macos) {
        println!("cargo:warning=cannot make the AU fixture bundle: {error}");
        return;
    }
    let binary = macos.join("ProWaveAuFixture");
    let sdk_sources = match std::fs::read_dir("tests/AudioUnitSDK/src/AudioUnitSDK") {
        Ok(dir) => dir
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == "cpp"))
            .collect::<Vec<_>>(),
        Err(error) => {
            println!("cargo:warning=cannot read the vendored AudioUnitSDK: {error}");
            return;
        }
    };
    let mut command = Command::new(std::env::var("CXX").unwrap_or_else(|_| "clang++".to_string()));
    command
        .arg("-std=c++23")
        .arg("-O1")
        .arg("-I")
        .arg("tests/AudioUnitSDK/include")
        .arg("tests/fixture_au.cpp")
        .args(&sdk_sources)
        .arg("-dynamiclib")
        .arg("-framework")
        .arg("AudioToolbox")
        .arg("-framework")
        .arg("CoreFoundation")
        .arg("-framework")
        .arg("CoreMIDI")
        .arg("-o")
        .arg(&binary);
    match command.status() {
        Ok(status) if status.success() => {}
        Ok(status) => panic!("the AU fixture did not build: {status}"),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            println!("cargo:warning=no C++ compiler for the AU test fixture; AU tests are skipped");
            return;
        }
        Err(error) => panic!("cannot run the C++ compiler: {error}"),
    }
    let plist = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleExecutable</key><string>ProWaveAuFixture</string>
    <key>CFBundleIdentifier</key><string>studio.prowave.test.au-fixture</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundleName</key><string>ProWave AU Fixture</string>
    <key>CFBundlePackageType</key><string>BNDL</string>
    <key>CFBundleShortVersionString</key><string>1.0</string>
    <key>CFBundleVersion</key><string>1</string>
    <key>AudioComponents</key>
    <array>
        <dict>
            <key>name</key><string>ProWave: CrashFixture</string>
            <key>description</key><string>ProWave crash fixture</string>
            <key>type</key><string>aufx</string>
            <key>subtype</key><string>pwfx</string>
            <key>manufacturer</key><string>PwAv</string>
            <key>version</key><integer>1</integer>
            <key>factoryFunction</key><string>FixtureFactory</string>
            <key>sandboxSafe</key><true/>
        </dict>
    </array>
</dict>
</plist>
"#;
    if let Err(error) = std::fs::write(bundle.join("Contents").join("Info.plist"), plist) {
        println!("cargo:warning=cannot write the AU fixture plist: {error}");
        return;
    }
    println!("cargo:rustc-env=AU_FIXTURE={}", bundle.display());
}
