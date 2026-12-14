#include "IpcClient.h"

#include <QClipboard>
#include <QDateTime>
#include <QGuiApplication>
#include <QUrl>

IpcClient::IpcClient(const QString &socketPath, QObject *parent)
    : QObject(parent), m_socketPath(socketPath) {
    if (auto *cb = QGuiApplication::clipboard()) {
        connect(cb, &QClipboard::dataChanged, this, [this]() {
            if (!m_autoClipboardSync || m_suppressClipboardEcho || !m_connected) {
                return;
            }
            if (auto *c = QGuiApplication::clipboard()) {
                QString txt = c->text();
                if (!txt.isEmpty()) {
                    pushClipboard(txt);
                }
            }
        });
    }
    connect(&m_rpcSocket, &QLocalSocket::connected, this, &IpcClient::onRpcConnected);
    connect(&m_rpcSocket, &QLocalSocket::disconnected, this, &IpcClient::onRpcDisconnected);
    connect(&m_rpcSocket, &QLocalSocket::readyRead, this, &IpcClient::onRpcReadyRead);
    connect(&m_rpcSocket, &QLocalSocket::errorOccurred, this, &IpcClient::onRpcError);

    connect(&m_eventSocket, &QLocalSocket::connected, this, &IpcClient::onEventConnected);
    connect(&m_eventSocket, &QLocalSocket::disconnected, this, &IpcClient::onEventDisconnected);
    connect(&m_eventSocket, &QLocalSocket::readyRead, this, &IpcClient::onEventReadyRead);
    connect(&m_eventSocket, &QLocalSocket::errorOccurred, this, [this](QLocalSocket::LocalSocketError) {
        m_eventBuffer.clear();
    });

    m_reconnectTimer.setInterval(3000);
    connect(&m_reconnectTimer, &QTimer::timeout, this, [this]() {
        if (!m_connected && m_rpcSocket.state() == QLocalSocket::UnconnectedState) {
            connectToDaemon();
        } else if (m_connected && m_eventSocket.state() == QLocalSocket::UnconnectedState && !m_socketPath.isEmpty()) {
            m_eventBuffer.clear();
            m_eventSocket.connectToServer(m_socketPath);
        }
    });
    m_reconnectTimer.start();
}

void IpcClient::setSocketPath(const QString &path) {
    if (m_socketPath == path) {
        return;
    }
    m_socketPath = path;
    emit socketPathChanged();
    m_rpcSocket.abort();
    m_eventSocket.abort();
    connectToDaemon();
}

void IpcClient::connectToDaemon() {
    if (m_socketPath.isEmpty()) {
        setLastError(QStringLiteral("IPC socket path is empty"));
        return;
    }
    m_rpcBuffer.clear();
    m_eventBuffer.clear();
    m_rpcSocket.abort();
    m_eventSocket.abort();
    m_rpcSocket.connectToServer(m_socketPath);
    m_eventSocket.connectToServer(m_socketPath);
}

void IpcClient::onRpcConnected() {
    m_connected = true;
    emit connectedChanged();
    setLastError(QString());
    appendLog(QStringLiteral("info"), QStringLiteral("Connected to daemon IPC at %1").arg(m_socketPath));
    refreshAll();
}

void IpcClient::onRpcDisconnected() {
    if (m_connected) {
        m_connected = false;
        emit connectedChanged();
        appendLog(QStringLiteral("warn"), QStringLiteral("Disconnected from daemon IPC"));
    }
    for (auto it = m_pending.begin(); it != m_pending.end(); ++it) {
        if (it.value()) {
            it.value()(QJsonValue::Null, QStringLiteral("IPC connection closed"));
        }
    }
    m_pending.clear();
}

void IpcClient::onRpcError(QLocalSocket::LocalSocketError) {
    if (m_connected) {
        m_connected = false;
        emit connectedChanged();
    }
    setLastError(m_rpcSocket.errorString());
}

void IpcClient::onEventConnected() {
    QJsonObject req;
    req.insert(QStringLiteral("id"), 0);
    req.insert(QStringLiteral("method"), QStringLiteral("subscribe"));
    req.insert(QStringLiteral("params"), QJsonObject());
    QByteArray line = QJsonDocument(req).toJson(QJsonDocument::Compact) + '\n';
    m_eventSocket.write(line);
    m_eventSocket.flush();
}

void IpcClient::onEventDisconnected() {
    m_eventBuffer.clear();
}

void IpcClient::onRpcReadyRead() {
    m_rpcBuffer.append(m_rpcSocket.readAll());
    while (true) {
        int idx = m_rpcBuffer.indexOf('\n');
        if (idx < 0) {
            break;
        }
        QByteArray line = m_rpcBuffer.left(idx).trimmed();
        m_rpcBuffer.remove(0, idx + 1);
        if (line.isEmpty()) {
            continue;
        }

        QJsonParseError parseErr;
        QJsonDocument doc = QJsonDocument::fromJson(line, &parseErr);
        if (parseErr.error != QJsonParseError::NoError || !doc.isObject()) {
            continue;
        }
        QJsonObject obj = doc.object();
        qint64 id = obj.value(QStringLiteral("id")).toInteger(-1);
        if (id < 0 || !m_pending.contains(id)) {
            continue;
        }
        RpcCallback cb = m_pending.take(id);
        if (!cb) {
            continue;
        }
        if (obj.contains(QStringLiteral("error")) && obj.value(QStringLiteral("error")).isObject()) {
            QString msg = obj.value(QStringLiteral("error")).toObject().value(QStringLiteral("message")).toString();
            cb(QJsonValue::Null, msg);
        } else {
            cb(obj.value(QStringLiteral("result")), QString());
        }
    }
}

void IpcClient::onEventReadyRead() {
    m_eventBuffer.append(m_eventSocket.readAll());
    while (true) {
        int idx = m_eventBuffer.indexOf('\n');
        if (idx < 0) {
            break;
        }
        QByteArray line = m_eventBuffer.left(idx).trimmed();
        m_eventBuffer.remove(0, idx + 1);
        if (line.isEmpty()) {
            continue;
        }

        QJsonDocument doc = QJsonDocument::fromJson(line);
        if (!doc.isObject()) {
            continue;
        }
        QJsonObject obj = doc.object();
        if (obj.contains(QStringLiteral("event"))) {
            handleEventNotification(
                obj.value(QStringLiteral("event")).toString(),
                obj.value(QStringLiteral("data")).toObject());
        }
    }
}

void IpcClient::callRpc(const QString &method, const QJsonObject &params, RpcCallback cb) {
    if (!m_connected || m_rpcSocket.state() != QLocalSocket::ConnectedState) {
        if (cb) {
            cb(QJsonValue::Null, QStringLiteral("Not connected to synkro-node daemon"));
        }
        return;
    }

    qint64 id = m_nextId++;
    if (cb) {
        m_pending.insert(id, cb);
    }

    QJsonObject req;
    req.insert(QStringLiteral("id"), id);
    req.insert(QStringLiteral("method"), method);
    req.insert(QStringLiteral("params"), params);

    QByteArray line = QJsonDocument(req).toJson(QJsonDocument::Compact) + '\n';
    m_rpcSocket.write(line);
    m_rpcSocket.flush();
}

void IpcClient::refreshAll() {
    callRpc(QStringLiteral("node_info"), QJsonObject(), [this](const QJsonValue &res, const QString &err) {
        if (!err.isEmpty()) {
            setLastError(err);
            return;
        }
        m_nodeInfo = res.toObject().toVariantMap();
        emit nodeInfoChanged();
    });

    callRpc(QStringLiteral("discovered_peers"), QJsonObject(), [this](const QJsonValue &res, const QString &err) {
        if (!err.isEmpty()) return;
        m_discoveredPeers = res.toArray().toVariantList();
        emit discoveredPeersChanged();
    });

    callRpc(QStringLiteral("trusted_peers"), QJsonObject(), [this](const QJsonValue &res, const QString &err) {
        if (!err.isEmpty()) return;
        m_trustedPeers = res.toArray().toVariantList();
        emit trustedPeersChanged();
    });

    QJsonObject auditParams;
    auditParams.insert(QStringLiteral("limit"), 50);
    callRpc(QStringLiteral("audit_events"), auditParams, [this](const QJsonValue &res, const QString &err) {
        if (!err.isEmpty()) return;
        m_auditEvents = res.toArray().toVariantList();
        emit auditEventsChanged();
    });

    QJsonObject limParams;
    limParams.insert(QStringLiteral("limit"), 50);
    callRpc(QStringLiteral("list_transfers"), limParams, [this](const QJsonValue &res, const QString &err) {
        if (!err.isEmpty()) return;
        m_fileTransfers = res.toArray().toVariantList();
        emit fileTransfersChanged();
    });
    callRpc(QStringLiteral("list_clipboard_events"), limParams, [this](const QJsonValue &res, const QString &err) {
        if (!err.isEmpty()) return;
        m_clipboardEvents = res.toArray().toVariantList();
        emit clipboardEventsChanged();
    });
    callRpc(QStringLiteral("list_notifications"), limParams, [this](const QJsonValue &res, const QString &err) {
        if (!err.isEmpty()) return;
        m_notificationEvents = res.toArray().toVariantList();
        emit notificationEventsChanged();
    });
    callRpc(QStringLiteral("list_workflows"), QJsonObject(), [this](const QJsonValue &res, const QString &err) {
        if (!err.isEmpty()) return;
        m_workflows = res.toArray().toVariantList();
        emit workflowsChanged();
    });
    callRpc(QStringLiteral("list_workflow_runs"), limParams, [this](const QJsonValue &res, const QString &err) {
        if (!err.isEmpty()) return;
        m_workflowRuns = res.toArray().toVariantList();
        emit workflowRunsChanged();
    });
}

void IpcClient::pairWithAddr(const QString &addr) {
    QJsonObject params;
    params.insert(QStringLiteral("addr"), addr.trimmed());
    callRpc(QStringLiteral("pair_with_addr"), params, [this](const QJsonValue &res, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Pairing failed: %1").arg(err), true);
            return;
        }
        m_outgoingPairing = res.toObject().toVariantMap();
        emit outgoingPairingChanged();
    });
}

void IpcClient::pairViaRelay(const QString &deviceId) {
    QJsonObject params;
    params.insert(QStringLiteral("device_id"), deviceId.trimmed());
    callRpc(QStringLiteral("pair_via_relay"), params, [this](const QJsonValue &res, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Relay pairing failed: %1").arg(err), true);
            return;
        }
        m_outgoingPairing = res.toObject().toVariantMap();
        emit outgoingPairingChanged();
    });
}

void IpcClient::approvePairing(const QString &sessionId, const QString &shortCode) {
    QJsonObject params;
    params.insert(QStringLiteral("session_id"), sessionId);
    params.insert(QStringLiteral("short_code"), shortCode);
    callRpc(QStringLiteral("approve_pairing"), params, [this](const QJsonValue &, const QString &err) {
        m_pendingIncomingPairing.clear();
        emit pendingIncomingPairingChanged();
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Approve failed: %1").arg(err), true);
        } else {
            refreshAll();
        }
    });
}

void IpcClient::rejectPairing(const QString &sessionId, const QString &reason) {
    QJsonObject params;
    params.insert(QStringLiteral("session_id"), sessionId);
    params.insert(QStringLiteral("reason"), reason);
    callRpc(QStringLiteral("reject_pairing"), params, [this](const QJsonValue &, const QString &err) {
        m_pendingIncomingPairing.clear();
        emit pendingIncomingPairingChanged();
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Reject failed: %1").arg(err), true);
        }
    });
}

void IpcClient::connectTrusted(const QString &deviceId, const QString &addr) {
    QJsonObject params;
    params.insert(QStringLiteral("device_id"), deviceId);
    params.insert(QStringLiteral("addr"), addr.trimmed());
    callRpc(QStringLiteral("connect_trusted"), params, [this](const QJsonValue &, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Connect failed: %1").arg(err), true);
        } else {
            refreshAll();
        }
    });
}

void IpcClient::pingPeer(const QString &deviceId) {
    QJsonObject params;
    params.insert(QStringLiteral("device_id"), deviceId);
    callRpc(QStringLiteral("ping_peer"), params, [this, deviceId](const QJsonValue &res, const QString &err) {
        if (!err.isEmpty()) {
            m_lastPingStatus = QStringLiteral("Ping failed: %1").arg(err);
            emit lastPingStatusChanged();
            emit toastMessage(m_lastPingStatus, true);
        } else {
            qint64 rtt = res.toObject().value(QStringLiteral("rtt_ms")).toInteger(0);
            m_lastPingStatus = QStringLiteral("Pong from %1: %2 ms").arg(deviceId.left(8)).arg(rtt);
            emit lastPingStatusChanged();
            refreshAll();
        }
    });
}

void IpcClient::revokePeer(const QString &deviceId, const QString &reason) {
    QJsonObject params;
    params.insert(QStringLiteral("device_id"), deviceId);
    params.insert(QStringLiteral("reason"), reason);
    callRpc(QStringLiteral("revoke_peer"), params, [this](const QJsonValue &, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Revoke failed: %1").arg(err), true);
        } else {
            refreshAll();
        }
    });
}

void IpcClient::setCapability(const QString &deviceId, const QString &capability, bool granted) {
    QJsonObject params;
    params.insert(QStringLiteral("device_id"), deviceId);
    params.insert(QStringLiteral("capability"), capability);
    params.insert(QStringLiteral("granted"), granted);
    callRpc(QStringLiteral("set_capability"), params, [this](const QJsonValue &, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Capability update failed: %1").arg(err), true);
        } else {
            refreshAll();
        }
    });
}

void IpcClient::clearOutgoingPairing() {
    m_outgoingPairing.clear();
    emit outgoingPairingChanged();
}

void IpcClient::copyToClipboard(const QString &text) {
    if (auto *cb = QGuiApplication::clipboard()) {
        m_suppressClipboardEcho = true;
        cb->setText(text);
        m_suppressClipboardEcho = false;
    }
}

void IpcClient::setAutoClipboardSync(bool enabled) {
    if (m_autoClipboardSync != enabled) {
        m_autoClipboardSync = enabled;
        emit autoClipboardSyncChanged();
    }
}

void IpcClient::sendFile(const QString &deviceId, const QString &fileUrlOrPath) {
    QString path = fileUrlOrPath.trimmed();
    if (path.startsWith(QStringLiteral("file://"))) {
        path = QUrl(path).toLocalFile();
    }
    QJsonObject params;
    params.insert(QStringLiteral("device_id"), deviceId);
    params.insert(QStringLiteral("file_path"), path);
    callRpc(QStringLiteral("send_file"), params, [this](const QJsonValue &, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Send file failed: %1").arg(err), true);
        } else {
            refreshAll();
        }
    });
}

void IpcClient::acceptTransfer(const QString &transferId, const QString &destDir) {
    QJsonObject params;
    params.insert(QStringLiteral("transfer_id"), transferId);
    if (!destDir.trimmed().isEmpty()) {
        params.insert(QStringLiteral("dest_dir"), destDir.trimmed());
    }
    callRpc(QStringLiteral("accept_transfer"), params, [this, transferId](const QJsonValue &, const QString &err) {
        for (int i = m_pendingFileOffers.size() - 1; i >= 0; --i) {
            if (m_pendingFileOffers.at(i).toMap().value(QStringLiteral("transfer_id")).toString() == transferId) {
                m_pendingFileOffers.removeAt(i);
            }
        }
        emit pendingFileOffersChanged();
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Accept transfer failed: %1").arg(err), true);
        } else {
            refreshAll();
        }
    });
}

void IpcClient::rejectTransfer(const QString &transferId, const QString &reason) {
    QJsonObject params;
    params.insert(QStringLiteral("transfer_id"), transferId);
    params.insert(QStringLiteral("reason"), reason);
    callRpc(QStringLiteral("reject_transfer"), params, [this, transferId](const QJsonValue &, const QString &err) {
        for (int i = m_pendingFileOffers.size() - 1; i >= 0; --i) {
            if (m_pendingFileOffers.at(i).toMap().value(QStringLiteral("transfer_id")).toString() == transferId) {
                m_pendingFileOffers.removeAt(i);
            }
        }
        emit pendingFileOffersChanged();
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Reject transfer failed: %1").arg(err), true);
        } else {
            refreshAll();
        }
    });
}

void IpcClient::pushClipboard(const QString &text) {
    QJsonObject params;
    params.insert(QStringLiteral("text"), text);
    callRpc(QStringLiteral("push_clipboard"), params, [this](const QJsonValue &, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Clipboard push failed: %1").arg(err), true);
        } else {
            refreshAll();
        }
    });
}

void IpcClient::setDevicePolicy(const QString &deviceId, bool clipboardEnabled, bool notificationEnabled) {
    QJsonObject params;
    params.insert(QStringLiteral("device_id"), deviceId);
    params.insert(QStringLiteral("clipboard_sync_enabled"), clipboardEnabled);
    params.insert(QStringLiteral("notification_sync_enabled"), notificationEnabled);
    callRpc(QStringLiteral("set_device_policy"), params, [this](const QJsonValue &, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Policy update failed: %1").arg(err), true);
        } else {
            refreshAll();
        }
    });
}

void IpcClient::sendNotification(const QString &deviceId, const QString &appName, const QString &title, const QString &body) {
    QJsonObject params;
    params.insert(QStringLiteral("device_id"), deviceId);
    params.insert(QStringLiteral("app_name"), appName);
    params.insert(QStringLiteral("title"), title);
    params.insert(QStringLiteral("body"), body);
    callRpc(QStringLiteral("send_notification"), params, [this](const QJsonValue &, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Send notification failed: %1").arg(err), true);
        }
    });
}

void IpcClient::sendRemoteAction(const QString &deviceId, const QString &actionType, const QString &targetArg) {
    QJsonObject params;
    params.insert(QStringLiteral("device_id"), deviceId);
    params.insert(QStringLiteral("action_type"), actionType);
    params.insert(QStringLiteral("target_arg"), targetArg);
    callRpc(QStringLiteral("send_remote_action"), params, [this](const QJsonValue &res, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Remote action failed: %1").arg(err), true);
        } else {
            QJsonObject obj = res.toObject();
            bool ok = obj.value(QStringLiteral("ok")).toBool();
            if (!ok) {
                QString msg = obj.value(QStringLiteral("message")).toString();
                emit toastMessage(msg, true);
            }
            refreshAll();
        }
    });
}

void IpcClient::saveWorkflow(const QString &definitionJson) {
    QJsonObject params;
    params.insert(QStringLiteral("definition_json"), definitionJson);
    callRpc(QStringLiteral("save_workflow"), params, [this](const QJsonValue &, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Save workflow failed: %1").arg(err), true);
        } else {
            refreshAll();
        }
    });
}

void IpcClient::setWorkflowEnabled(const QString &workflowId, bool enabled) {
    QJsonObject params;
    params.insert(QStringLiteral("workflow_id"), workflowId);
    params.insert(QStringLiteral("enabled"), enabled);
    callRpc(QStringLiteral("set_workflow_enabled"), params, [this](const QJsonValue &, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Toggle workflow failed: %1").arg(err), true);
        } else {
            refreshAll();
        }
    });
}

void IpcClient::deleteWorkflow(const QString &workflowId) {
    QJsonObject params;
    params.insert(QStringLiteral("workflow_id"), workflowId);
    callRpc(QStringLiteral("delete_workflow"), params, [this](const QJsonValue &, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Delete workflow failed: %1").arg(err), true);
        } else {
            refreshAll();
        }
    });
}

void IpcClient::triggerWorkflow(const QString &workflowId) {
    QJsonObject params;
    params.insert(QStringLiteral("workflow_id"), workflowId);
    callRpc(QStringLiteral("trigger_workflow"), params, [this](const QJsonValue &res, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Workflow run failed: %1").arg(err), true);
        } else {
            QString status = res.toObject().value(QStringLiteral("status")).toString();
            if (status != QStringLiteral("completed")) {
                emit toastMessage(QStringLiteral("Workflow run: %1").arg(status), true);
            }
            refreshAll();
        }
    });
}

void IpcClient::setPeerRemoteEndpoint(const QString &deviceId, const QString &endpoint) {
    QJsonObject params;
    params.insert(QStringLiteral("device_id"), deviceId);
    params.insert(QStringLiteral("remote_endpoint"), endpoint.trimmed());
    callRpc(QStringLiteral("set_peer_remote_endpoint"), params, [this](const QJsonValue &, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Remote endpoint failed: %1").arg(err), true);
        } else {
            refreshAll();
        }
    });
}

void IpcClient::setRelayAddr(const QString &relayAddr) {
    QJsonObject params;
    params.insert(QStringLiteral("relay_addr"), relayAddr.trimmed());
    callRpc(QStringLiteral("set_relay_addr"), params, [this](const QJsonValue &, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Relay update failed: %1").arg(err), true);
        } else {
            refreshAll();
        }
    });
}

void IpcClient::connectViaRelay(const QString &deviceId) {
    QJsonObject params;
    params.insert(QStringLiteral("device_id"), deviceId);
    callRpc(QStringLiteral("connect_via_relay"), params, [this](const QJsonValue &, const QString &err) {
        if (!err.isEmpty()) {
            emit toastMessage(QStringLiteral("Relay connect failed: %1").arg(err), true);
        } else {
            refreshAll();
        }
    });
}

void IpcClient::handleEventNotification(const QString &eventName, const QJsonObject &data) {
    if (eventName == QStringLiteral("PeerDiscovered") || eventName == QStringLiteral("PeerLost")) {
        appendLog(QStringLiteral("info"), QStringLiteral("%1: %2").arg(eventName, data.value(QStringLiteral("display_name")).toString(data.value(QStringLiteral("short_id")).toString())));
        refreshAll();
    } else if (eventName == QStringLiteral("PairingRequested")) {
        m_pendingIncomingPairing = data.toVariantMap();
        emit pendingIncomingPairingChanged();
        appendLog(QStringLiteral("info"), QStringLiteral("Incoming pairing request from %1 (code %2)")
            .arg(data.value(QStringLiteral("peer_name")).toString(),
                 data.value(QStringLiteral("short_code")).toString()));
    } else if (eventName == QStringLiteral("PairingCompleted")) {
        m_outgoingPairing.clear();
        emit outgoingPairingChanged();
        m_pendingIncomingPairing.clear();
        emit pendingIncomingPairingChanged();
        emit toastMessage(QStringLiteral("Paired with %1").arg(data.value(QStringLiteral("peer_name")).toString()), false);
        appendLog(QStringLiteral("info"), QStringLiteral("Pairing completed with %1").arg(data.value(QStringLiteral("peer_name")).toString()));
        refreshAll();
    } else if (eventName == QStringLiteral("ConnectionChanged")) {
        appendLog(QStringLiteral("info"), QStringLiteral("Peer %1 -> %2")
            .arg(data.value(QStringLiteral("peer_short_id")).toString(),
                 data.value(QStringLiteral("state")).toString()));
        refreshAll();
    } else if (eventName == QStringLiteral("PeerRevoked")) {
        appendLog(QStringLiteral("warn"), QStringLiteral("Peer %1 revoked").arg(data.value(QStringLiteral("peer_short_id")).toString()));
        refreshAll();
    } else if (eventName == QStringLiteral("Heartbeat")) {
        appendLog(QStringLiteral("debug"), QStringLiteral("Heartbeat %1 (%2 ms)")
            .arg(data.value(QStringLiteral("peer_short_id")).toString())
            .arg(data.value(QStringLiteral("rtt_ms")).toInteger()));
    } else if (eventName == QStringLiteral("Diagnostic")) {
        QString lvl = data.value(QStringLiteral("level")).toString(QStringLiteral("info"));
        QString msg = data.value(QStringLiteral("message")).toString();
        appendLog(lvl, msg);
        if (lvl == QStringLiteral("error")) {
            m_outgoingPairing.clear();
            emit outgoingPairingChanged();
            emit toastMessage(msg, true);
        }
    } else if (eventName == QStringLiteral("FileOfferReceived")) {
        m_pendingFileOffers.prepend(data.toVariantMap());
        emit pendingFileOffersChanged();
        emit toastMessage(QStringLiteral("Incoming file: %1").arg(data.value(QStringLiteral("file_name")).toString()), false);
        refreshAll();
    } else if (eventName == QStringLiteral("FileTransferProgress")) {
        refreshAll();
    } else if (eventName == QStringLiteral("FileTransferCompleted")) {
        bool ok = data.value(QStringLiteral("ok")).toBool();
        QString fname = data.value(QStringLiteral("file_name")).toString();
        emit toastMessage(ok ? QStringLiteral("Transfer completed: %1").arg(fname) : QStringLiteral("Transfer failed: %1").arg(data.value(QStringLiteral("error")).toString()), !ok);
        refreshAll();
    } else if (eventName == QStringLiteral("ClipboardUpdated")) {
        QString txt = data.value(QStringLiteral("text")).toString();
        if (auto *cb = QGuiApplication::clipboard()) {
            m_suppressClipboardEcho = true;
            cb->setText(txt);
            m_suppressClipboardEcho = false;
        }
        emit toastMessage(QStringLiteral("Clipboard synced from peer"), false);
        refreshAll();
    } else if (eventName == QStringLiteral("NotificationReceived")) {
        emit toastMessage(QStringLiteral("[%1] %2").arg(data.value(QStringLiteral("app_name")).toString(), data.value(QStringLiteral("title")).toString()), false);
        refreshAll();
    } else if (eventName == QStringLiteral("DeviceStatusUpdated")) {
        refreshAll();
    } else if (eventName == QStringLiteral("WorkflowRunUpdated")) {
        refreshAll();
    }
}

void IpcClient::appendLog(const QString &level, const QString &message) {
    QVariantMap entry;
    entry.insert(QStringLiteral("timestamp"), QDateTime::currentDateTime().toString(QStringLiteral("HH:mm:ss")));
    entry.insert(QStringLiteral("level"), level);
    entry.insert(QStringLiteral("message"), message);
    m_diagnosticLogs.prepend(entry);
    while (m_diagnosticLogs.size() > 100) {
        m_diagnosticLogs.removeLast();
    }
    emit diagnosticLogsChanged();
}

void IpcClient::setLastError(const QString &err) {
    if (m_lastError != err) {
        m_lastError = err;
        emit lastErrorChanged();
    }
}
