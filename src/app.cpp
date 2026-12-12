// SPDX-License-Identifier: GPL-3.0-or-later
//
// Starts the Qt side on the main thread: the application, its identity
// (Wayland app id, X11 class and icon, from vrturner.desktop), and the QML
// engine with the window or, for --tray, the tray icon.
//
// A QApplication rather than a QGuiApplication: on desktops without a
// StatusNotifier tray, Qt's tray icon falls back to Qt Widgets. CXX-Qt
// doesn't wrap QApplication (nor these identity calls), hence C++.

#include <QtCore/QUrl>
#include <QtGui/QIcon>
#include <QtQml/QQmlApplicationEngine>
#include <QtWidgets/QApplication>

#include <cstdio>

extern "C" int vrturner_run_ui(int tray)
{
    static int argc = 1;
    static char arg0[] = "vrturner";
    static char *argv[] = {arg0, nullptr};
    QApplication app(argc, argv);

    QGuiApplication::setApplicationName(QStringLiteral("vrturner"));
    QGuiApplication::setApplicationDisplayName(QStringLiteral("vrturner"));
    QGuiApplication::setDesktopFileName(QStringLiteral("vrturner"));
    // The installed theme icon; the built-in copy when running from a build.
    QGuiApplication::setWindowIcon(QIcon::fromTheme(
        QStringLiteral("vrturner"),
        QIcon(QStringLiteral(":/qt/qml/vrturner/data/icons/hicolor/64x64/apps/vrturner.png"))));
    if (tray)
        QGuiApplication::setQuitOnLastWindowClosed(false);

    QQmlApplicationEngine engine;
    engine.load(QUrl(tray ? QStringLiteral("qrc:/qt/qml/vrturner/qml/tray.qml")
                          : QStringLiteral("qrc:/qt/qml/vrturner/qml/main.qml")));
    if (engine.rootObjects().isEmpty()) {
        std::fprintf(stderr, "vrturner: the %s couldn't be loaded (see the QML errors above)\n",
                     tray ? "tray icon" : "window");
        return 1;
    }
    return app.exec();
}
