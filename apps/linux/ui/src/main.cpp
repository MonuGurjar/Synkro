#include <QCommandLineParser>
#include <QDir>
#include <QFileInfo>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QStandardPaths>

#include "IpcClient.h"

int main(int argc, char *argv[]) {
    QGuiApplication app(argc, argv);
    app.setApplicationName(QStringLiteral("SYNKRO"));
    app.setOrganizationName(QStringLiteral("VOID"));
    app.setApplicationVersion(QStringLiteral("0.1.0"));

    QQuickStyle::setStyle(QStringLiteral("Basic"));

    QCommandLineParser parser;
    parser.setApplicationDescription(QStringLiteral("SYNKRO Linux Desktop UI (Qt 6 / QML)"));
    parser.addHelpOption();
    parser.addVersionOption();

    QString defaultSocket = qEnvironmentVariable("SYNKRO_IPC_SOCKET");
    if (defaultSocket.isEmpty()) {
        QString runtimeDir = QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation);
        if (runtimeDir.isEmpty()) {
            runtimeDir = QDir::tempPath();
        }
        defaultSocket = runtimeDir + QStringLiteral("/synkro.sock");
        if (!QFileInfo::exists(defaultSocket)) {
            QString user = qEnvironmentVariable("USER");
            if (!user.isEmpty()) {
                QString sysSock = QDir::tempPath() + QStringLiteral("/synkro-") + user + QStringLiteral(".sock");
                if (QFileInfo::exists(sysSock)) {
                    defaultSocket = sysSock;
                }
            }
        }
    }

    QCommandLineOption socketOpt(
        {QStringLiteral("s"), QStringLiteral("socket")},
        QStringLiteral("Path to synkro-node IPC Unix domain socket"),
        QStringLiteral("path"),
        defaultSocket);
    parser.addOption(socketOpt);
    parser.process(app);

    IpcClient ipcClient(parser.value(socketOpt));
    ipcClient.connectToDaemon();

    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty(QStringLiteral("ipc"), &ipcClient);

    const QUrl url(QStringLiteral("qrc:/qml/Main.qml"));
    QObject::connect(
        &engine,
        &QQmlApplicationEngine::objectCreationFailed,
        &app,
        []() { QCoreApplication::exit(-1); },
        Qt::QueuedConnection);
    engine.load(url);

    return app.exec();
}
