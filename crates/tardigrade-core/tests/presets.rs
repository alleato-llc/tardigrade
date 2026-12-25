//! The CMake size preset: written into CMakePresets.json and taken back
//! out exactly, whatever shape the file was in.

use tardigrade_core::project::presets::{self, NAME};

const EMPTY_ARRAYS: &str = r#"{
  "version": 6,
  "configurePresets": [],
  "buildPresets": [ ]
}
"#;

const WITH_OTHERS: &str = r#"{
  "version": 3,
  "cmakeMinimumRequired": { "major": 3, "minor": 21 },
  "configurePresets": [
    {
      "name": "dev",
      "binaryDir": "build/dev",
      "cacheVariables": { "CMAKE_BUILD_TYPE": "Debug" }
    }
  ]
}
"#;

const TABS_AND_STRINGS: &str = "{\n\t\"version\": 4,\n\t\"x\": \"a \\\"configurePresets\\\": [ trick\",\n\t\"configurePresets\": [{\"name\": \"a\"}]\n}\n";

#[test]
fn a_new_file_is_made_and_goes_again() {
    let made = presets::install(None).unwrap();
    assert!(presets::installed(Some(&made)).unwrap());
    let json: serde_json::Value = serde_json::from_str(&made).unwrap();
    assert_eq!(json["version"], 3);
    assert_eq!(json["buildPresets"][0]["configurePreset"], NAME);
    assert_eq!(presets::remove(Some(&made)).unwrap(), None, "the file goes");
}

#[test]
fn installing_into_any_shape_comes_back_out_byte_for_byte() {
    for original in [EMPTY_ARRAYS, WITH_OTHERS, TABS_AND_STRINGS] {
        let installed = presets::install(Some(original)).unwrap();
        assert!(presets::installed(Some(&installed)).unwrap(), "{installed}");
        assert!(!presets::installed(Some(original)).unwrap());
        // The user's presets are all still there.
        let before: serde_json::Value = serde_json::from_str(original).unwrap();
        let after: serde_json::Value = serde_json::from_str(&installed).unwrap();
        for p in before["configurePresets"].as_array().unwrap() {
            assert!(after["configurePresets"].as_array().unwrap().contains(p));
        }
        assert_eq!(
            presets::install(Some(&installed)).unwrap(),
            installed,
            "twice is once"
        );
        assert_eq!(
            presets::remove(Some(&installed)).unwrap().as_deref(),
            Some(original)
        );
    }
    assert_eq!(
        presets::remove(Some(WITH_OTHERS)).unwrap().as_deref(),
        Some(WITH_OTHERS)
    );
}

#[test]
fn refusals() {
    let old = r#"{ "version": 2, "configurePresets": [] }"#;
    assert!(presets::install(Some(old))
        .unwrap_err()
        .contains("version 3"));
    let theirs = r#"{ "version": 3, "configurePresets": [ { "name": "tardigrade-min-size" } ] }"#;
    assert!(presets::install(Some(theirs))
        .unwrap_err()
        .contains("did not write"));
    assert!(presets::install(Some("{ not json")).is_err());
    let not_list = r#"{ "version": 3, "configurePresets": {} }"#;
    assert!(presets::install(Some(not_list))
        .unwrap_err()
        .contains("not a list"));
    // Edited by hand after install: remove will not guess.
    let installed = presets::install(Some(WITH_OTHERS)).unwrap();
    let edited = installed.replace(
        "\"configuration\": \"MinSizeRel\"",
        "\"configuration\": \"Release\"",
    );
    assert!(presets::remove(Some(&edited))
        .unwrap_err()
        .contains("edited by hand"));
}

/// CMake itself reads the preset and builds with it.
#[test]
fn cmake_accepts_the_preset() {
    if std::process::Command::new("cmake")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("note: no cmake; skipping");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("CMakeLists.txt"),
        "cmake_minimum_required(VERSION 3.21)\nproject(p C)\nadd_executable(p main.c)\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("main.c"), "int main(void){return 0;}\n").unwrap();
    std::fs::write(
        dir.path().join("CMakePresets.json"),
        presets::install(None).unwrap(),
    )
    .unwrap();
    let configure = std::process::Command::new("cmake")
        .args(["--preset", NAME])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        configure.status.success(),
        "{}",
        String::from_utf8_lossy(&configure.stderr)
    );
    let build = std::process::Command::new("cmake")
        .args(["--build", "--preset", NAME])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    assert!(
        dir.path().join("build-tardigrade/p").exists()
            || dir.path().join("build-tardigrade/p.exe").exists()
    );
}
