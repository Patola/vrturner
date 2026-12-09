// SPDX-License-Identifier: GPL-3.0-or-later
//
// Builds the small C++ layer over OpenVR (src/steamvr/shim.cpp) and links
// the system libopenvr_api, then lets CXX-Qt build the window's QML module
// (qml/main.qml, src/ui.rs) against the system Qt 6.

use std::env;
use std::path::PathBuf;
use std::process::Command;

use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn run(cmd: &mut Command) {
    let status = cmd.status().unwrap_or_else(|e| panic!("failed to run {cmd:?}: {e}"));
    assert!(status.success(), "command failed: {cmd:?}");
}

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let cxx = env::var("CXX").unwrap_or_else(|_| "c++".into());
    let src = "src/steamvr/shim.cpp";
    let obj = out.join("shim.o");
    let lib = out.join("libsvrshim.a");

    run(Command::new(&cxx)
        .args(["-std=c++17", "-O2", "-fPIC", "-Wall", "-Wextra", "-c", src, "-o"])
        .arg(&obj));
    run(Command::new("ar").arg("crs").arg(&lib).arg(&obj));

    println!("cargo:rerun-if-changed={src}");
    println!("cargo:rerun-if-env-changed=CXX");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=svrshim");
    println!("cargo:rustc-link-lib=dylib=openvr_api");
    println!("cargo:rustc-link-lib=dylib=stdc++");

    CxxQtBuilder::new_qml_module(QmlModule::new("vrturner").qml_files(["qml/main.qml"]))
        .files(["src/ui.rs"])
        .cpp_files(["src/app_identity.cpp"])
        .build();
}
