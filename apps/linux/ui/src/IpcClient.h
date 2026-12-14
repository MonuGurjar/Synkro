#pragma once

#include <QObject>
#include <QLocalSocket>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>
#include <QHash>
#include <functional>

class IpcClient : public QObject {
    Q_OBJECT

    Q_PROPERTY(bool connected READ connected NOTIFY connectedChanged)
    Q_PROPERTY(QString socketPath READ socketPath WRITE setSocketPath NOTIFY socketPathChanged)
    Q_PROPERTY(QString lastError READ lastError NOTIFY lastErrorChanged)
    Q_PROPERTY(QVariantMap nodeInfo READ nodeInfo NOTIFY nodeInfoChanged)
    Q_PROPERTY(QVariantList discoveredPeers READ discoveredPeers NOTIFY discoveredPeersChanged)
    Q_PROPERTY(QVariantList trustedPeers READ trustedPeers NOTIFY trustedPeersChanged)
    Q_PROPERTY(QVariantList auditEvents READ auditEvents NOTIFY auditEventsChanged)
    Q_PROPERTY(QVariantList diagnosticLogs READ diagnosticLogs NOTIFY diagnosticLogsChanged)
    Q_PROPERTY(QVariantMap pendingIncomingPairing READ pendingIncomingPairing NOTIFY pendingIncomingPairingChanged)
    Q_PROPERTY(QVariantMap outgoingPairing READ outgoingPairing NOTIFY outgoingPairingChanged)
    Q_PROPERTY(QString lastPingStatus READ lastPingStatus NOTIFY lastPingStatusChanged)
    Q_PROPERTY(QVariantList fileTransfers READ fileTransfers NOTIFY fileTransfersChanged)
    Q_PROPERTY(QVariantList pendingFileOffers READ pendingFileOffers NOTIFY pendingFileOffersChanged)
    Q_PROPERTY(QVariantList clipboardEvents READ clipboardEvents NOTIFY clipboardEventsChanged)
    Q_PROPERTY(QVariantList notificationEvents READ notificationEvents NOTIFY notificationEventsChanged)
    Q_PROPERTY(QVariantList workflows READ workflows NOTIFY workflowsChanged)
    Q_PROPERTY(QVariantList workflowRuns READ workflowRuns NOTIFY workflowRunsChanged)
    Q_PROPERTY(bool autoClipboardSync READ autoClipboardSync WRITE setAutoClipboardSync NOTIFY autoClipboardSyncChanged)

public:
    explicit IpcClient(const QString &socketPath, QObject *parent = nullptr);

    bool connected() const { return m_connected; }
    QString socketPath() const { return m_socketPath; }
    void setSocketPath(const QString &path);
    QString lastError() const { return m_lastError; }
    QVariantMap nodeInfo() const { return m_nodeInfo; }
    QVariantList discoveredPeers() const { return m_discoveredPeers; }
    QVariantList trustedPeers() const { return m_trustedPeers; }
    QVariantList auditEvents() const { return m_auditEvents; }
    QVariantList diagnosticLogs() const { return m_diagnosticLogs; }
    QVariantMap pendingIncomingPairing() const { return m_pendingIncomingPairing; }
    QVariantMap outgoingPairing() const { return m_outgoingPairing; }
    QString lastPingStatus() const { return m_lastPingStatus; }
    QVariantList fileTransfers() const { return m_fileTransfers; }
    QVariantList pendingFileOffers() const { return m_pendingFileOffers; }
    QVariantList clipboardEvents() const { return m_clipboardEvents; }
    QVariantList notificationEvents() const { return m_notificationEvents; }
    QVariantList workflows() const { return m_workflows; }
    QVariantList workflowRuns() const { return m_workflowRuns; }
    bool autoClipboardSync() const { return m_autoClipboardSync; }
    void setAutoClipboardSync(bool enabled);

    Q_INVOKABLE void connectToDaemon();
    Q_INVOKABLE void refreshAll();
    Q_INVOKABLE void pairWithAddr(const QString &addr);
    Q_INVOKABLE void pairViaRelay(const QString &deviceId);
    Q_INVOKABLE void approvePairing(const QString &sessionId, const QString &shortCode);
    Q_INVOKABLE void rejectPairing(const QString &sessionId, const QString &reason = QStringLiteral("rejected by user"));
    Q_INVOKABLE void connectTrusted(const QString &deviceId, const QString &addr);
    Q_INVOKABLE void pingPeer(const QString &deviceId);
    Q_INVOKABLE void revokePeer(const QString &deviceId, const QString &reason = QStringLiteral("revoked via Linux UI"));
    Q_INVOKABLE void setCapability(const QString &deviceId, const QString &capability, bool granted);
    Q_INVOKABLE void clearOutgoingPairing();
    Q_INVOKABLE void copyToClipboard(const QString &text);

    Q_INVOKABLE void sendFile(const QString &deviceId, const QString &fileUrlOrPath);
    Q_INVOKABLE void acceptTransfer(const QString &transferId, const QString &destDir = QString());
    Q_INVOKABLE void rejectTransfer(const QString &transferId, const QString &reason = QStringLiteral("rejected by user"));
    Q_INVOKABLE void pushClipboard(const QString &text);
    Q_INVOKABLE void setDevicePolicy(const QString &deviceId, bool clipboardEnabled, bool notificationEnabled);
    Q_INVOKABLE void sendNotification(const QString &deviceId, const QString &appName, const QString &title, const QString &body);
    Q_INVOKABLE void sendRemoteAction(const QString &deviceId, const QString &actionType, const QString &targetArg = QString());
    Q_INVOKABLE void saveWorkflow(const QString &definitionJson);
    Q_INVOKABLE void setWorkflowEnabled(const QString &workflowId, bool enabled);
    Q_INVOKABLE void deleteWorkflow(const QString &workflowId);
    Q_INVOKABLE void triggerWorkflow(const QString &workflowId);
    Q_INVOKABLE void setPeerRemoteEndpoint(const QString &deviceId, const QString &endpoint);
    Q_INVOKABLE void setRelayAddr(const QString &relayAddr);
    Q_INVOKABLE void connectViaRelay(const QString &deviceId);

signals:
    void connectedChanged();
    void socketPathChanged();
    void lastErrorChanged();
    void nodeInfoChanged();
    void discoveredPeersChanged();
    void trustedPeersChanged();
    void auditEventsChanged();
    void diagnosticLogsChanged();
    void pendingIncomingPairingChanged();
    void outgoingPairingChanged();
    void lastPingStatusChanged();
    void fileTransfersChanged();
    void pendingFileOffersChanged();
    void clipboardEventsChanged();
    void notificationEventsChanged();
    void workflowsChanged();
    void workflowRunsChanged();
    void autoClipboardSyncChanged();
    void toastMessage(const QString &message, bool isError);

private slots:
    void onRpcConnected();
    void onRpcDisconnected();
    void onRpcReadyRead();
    void onRpcError(QLocalSocket::LocalSocketError err);
    void onEventConnected();
    void onEventDisconnected();
    void onEventReadyRead();

private:
    using RpcCallback = std::function<void(const QJsonValue &result, const QString &error)>;

    void callRpc(const QString &method, const QJsonObject &params, RpcCallback cb = nullptr);
    void handleEventNotification(const QString &eventName, const QJsonObject &data);
    void appendLog(const QString &level, const QString &message);
    void setLastError(const QString &err);

    QString m_socketPath;
    QLocalSocket m_rpcSocket;
    QLocalSocket m_eventSocket;
    QByteArray m_rpcBuffer;
    QByteArray m_eventBuffer;
    QTimer m_reconnectTimer;

    bool m_connected = false;
    qint64 m_nextId = 1;
    QHash<qint64, RpcCallback> m_pending;

    QString m_lastError;
    QVariantMap m_nodeInfo;
    QVariantList m_discoveredPeers;
    QVariantList m_trustedPeers;
    QVariantList m_auditEvents;
    QVariantList m_diagnosticLogs;
    QVariantMap m_pendingIncomingPairing;
    QVariantMap m_outgoingPairing;
    QString m_lastPingStatus;
    QVariantList m_fileTransfers;
    QVariantList m_pendingFileOffers;
    QVariantList m_clipboardEvents;
    QVariantList m_notificationEvents;
    QVariantList m_workflows;
    QVariantList m_workflowRuns;
    bool m_autoClipboardSync = false;
    bool m_suppressClipboardEcho = false;
};
