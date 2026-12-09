// SPDX-License-Identifier: GPL-3.0-or-later
//
// Ties the running window to vrturner.desktop and its icon (Wayland app id,
// X11 class, taskbar icon). CXX-Qt doesn't wrap these QGuiApplication calls.

#include <QtGui/QGuiApplication>
#include <QtGui/QIcon>

extern "C" void vrturner_app_identity()
{
    QGuiApplication::setApplicationName(QStringLiteral("vrturner"));
    QGuiApplication::setApplicationDisplayName(QStringLiteral("vrturner"));
    QGuiApplication::setDesktopFileName(QStringLiteral("vrturner"));
    QGuiApplication::setWindowIcon(QIcon::fromTheme(QStringLiteral("vrturner")));
}
