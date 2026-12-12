// SPDX-License-Identifier: GPL-3.0-or-later
//
// Builds the small C++ layer over OpenVR (src/steamvr/shim.cpp) and links
// libopenvr_api, then lets CXX-Qt build the QML module (src/ui.rs, with the
// window qml/main.qml, the tray icon qml/tray.qml, and src/app.cpp, which
// starts them) against the system Qt 6.
//
// OpenVR: the system's shared libopenvr_api by default. With
// OPENVR_STATIC_DIR=<prefix>, a static libopenvr_api from <prefix>/lib with
// headers in <prefix>/include/openvr instead, for distributions that have no
// OpenVR package or an old one (packaging/openvr/build-static.sh makes it).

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

    let openvr_static = env::var_os("OPENVR_STATIC_DIR").map(PathBuf::from);
    let mut compile = Command::new(&cxx);
    compile.args(["-std=c++17", "-O2", "-fPIC", "-Wall", "-Wextra"]);
    if let Some(dir) = &openvr_static {
        compile.arg(format!("-I{}", dir.join("include").display()));
    }
    run(compile.args(["-c", src, "-o"]).arg(&obj));
    run(Command::new("ar").arg("crs").arg(&lib).arg(&obj));

    println!("cargo:rerun-if-changed={src}");
    println!("cargo:rerun-if-env-changed=CXX");
    println!("cargo:rerun-if-env-changed=OPENVR_STATIC_DIR");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=svrshim");
    match &openvr_static {
        Some(dir) => {
            println!("cargo:rustc-link-search=native={}", dir.join("lib").display());
            println!("cargo:rustc-link-lib=static=openvr_api");
            println!("cargo:rustc-link-lib=dylib=dl");
        }
        None => println!("cargo:rustc-link-lib=dylib=openvr_api"),
    }
    println!("cargo:rustc-link-lib=dylib=stdc++");

    // The window's QML goes in as a plain resource, not as one of the QML
    // module's files: CXX-Qt runs qmlcachegen over module files, and the C++
    // it generates calls Qt's private API, which ties the binary to the exact
    // Qt minor version it was built with (a distribution's Qt update would
    // break it). As a resource it's compiled when the window opens, which for
    // one small file costs nothing noticeable. Same URL as before:
    // qrc:/qt/qml/vrturner/qml/main.qml.
    CxxQtBuilder::new_qml_module(QmlModule::new("vrturner"))
        .qrc_resources(["qml/main.qml", "qml/tray.qml", "data/icons/hicolor/64x64/apps/vrturner.png"])
        .files(["src/ui.rs"])
        .cpp_files(["src/app.cpp"])
        .qt_module("Widgets")
        .build();

    // Qt Widgets' only user is src/app.cpp (QApplication), which sits in the
    // archive CXX-Qt just built; the Qt libraries are named before it. rustc
    // links with --as-needed, and a strict linker (Fedora's) drops a library
    // nothing has asked for yet: name Widgets again after the archive.
    println!("cargo:rustc-link-lib=dylib=Qt6Widgets");
}
