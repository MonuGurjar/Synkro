package dev.voidsynkro.synkro.service

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import java.net.Inet4Address
import java.net.InetAddress
import java.nio.charset.StandardCharsets
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.atomic.AtomicBoolean

class AndroidNsdDiscovery(
    context: Context,
    private val localDeviceId: String,
    private val localDisplayName: String,
    private val listenPort: Int,
    private val onPeerResolved: (deviceId: String, name: String, platform: String, proto: UInt, addrs: List<String>) -> Unit,
    private val onPeerLost: (deviceId: String) -> Unit,
    private val onDiagnostic: (level: String, message: String) -> Unit,
) {
    companion object {
        private const val SERVICE_TYPE = "_synkro._udp."
    }

    private val nsdManager = context.getSystemService(Context.NSD_SERVICE) as NsdManager
    private val resolveQueue = ConcurrentLinkedQueue<NsdServiceInfo>()
    private val serviceNameToDeviceId = ConcurrentHashMap<String, String>()
    private val resolving = AtomicBoolean(false)

    private var registrationListener: NsdManager.RegistrationListener? = null
    private var discoveryListener: NsdManager.DiscoveryListener? = null
    @Volatile
    private var stopped = false

    fun start() {
        stopped = false
        registerService()
        startDiscovery()
    }

    fun stop() {
        stopped = true
        resolveQueue.clear()
        registrationListener?.let {
            runCatching { nsdManager.unregisterService(it) }
        }
        registrationListener = null
        discoveryListener?.let {
            runCatching { nsdManager.stopServiceDiscovery(it) }
        }
        discoveryListener = null
    }

    private fun registerService() {
        val info = NsdServiceInfo().apply {
            serviceName = "synkro-${localDeviceId.take(8)}"
            serviceType = SERVICE_TYPE
            port = listenPort
            setAttribute("device_id", localDeviceId)
            setAttribute("name", localDisplayName)
            setAttribute("platform", "android")
            setAttribute("proto", "1")
            setAttribute("proto_ver", "1")
        }

        val listener = object : NsdManager.RegistrationListener {
            override fun onServiceRegistered(serviceInfo: NsdServiceInfo) {
                onDiagnostic("info", "NSD registered ${serviceInfo.serviceName} on port $listenPort")
            }

            override fun onRegistrationFailed(serviceInfo: NsdServiceInfo, errorCode: Int) {
                onDiagnostic("warn", "NSD registration failed: code $errorCode")
            }

            override fun onServiceUnregistered(serviceInfo: NsdServiceInfo) {}
            override fun onUnregistrationFailed(serviceInfo: NsdServiceInfo, errorCode: Int) {}
        }
        registrationListener = listener
        runCatching {
            nsdManager.registerService(info, NsdManager.PROTOCOL_DNS_SD, listener)
        }.onFailure {
            onDiagnostic("warn", "NSD registerService threw: ${it.message}")
        }
    }

    private fun startDiscovery() {
        val listener = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(regType: String) {
                onDiagnostic("info", "NSD discovery started for $regType")
            }

            override fun onServiceFound(serviceInfo: NsdServiceInfo) {
                if (stopped) return
                resolveQueue.offer(serviceInfo)
                drainResolveQueue()
            }

            override fun onServiceLost(serviceInfo: NsdServiceInfo) {
                onDiagnostic("info", "NSD service lost: ${serviceInfo.serviceName}")
                val lostId = serviceNameToDeviceId.remove(serviceInfo.serviceName)
                if (lostId != null) {
                    onPeerLost(lostId)
                }
            }

            override fun onDiscoveryStopped(serviceType: String) {}

            override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
                onDiagnostic("warn", "NSD startDiscovery failed: code $errorCode")
            }

            override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {}
        }
        discoveryListener = listener
        runCatching {
            nsdManager.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, listener)
        }.onFailure {
            onDiagnostic("warn", "NSD discoverServices threw: ${it.message}")
        }
    }

    @Suppress("DEPRECATION")
    private fun drainResolveQueue() {
        if (stopped || !resolving.compareAndSet(false, true)) return
        val next = resolveQueue.poll()
        if (next == null) {
            resolving.set(false)
            return
        }

        runCatching {
            nsdManager.resolveService(next, object : NsdManager.ResolveListener {
                override fun onResolveFailed(serviceInfo: NsdServiceInfo, errorCode: Int) {
                    resolving.set(false)
                    drainResolveQueue()
                }

                override fun onServiceResolved(serviceInfo: NsdServiceInfo) {
                    handleResolved(serviceInfo)
                    resolving.set(false)
                    drainResolveQueue()
                }
            })
        }.onFailure {
            resolving.set(false)
            drainResolveQueue()
        }
    }

    @Suppress("DEPRECATION")
    private fun handleResolved(info: NsdServiceInfo) {
        val attrs = info.attributes
        val deviceIdBytes = attrs["device_id"] ?: return
        val deviceId = String(deviceIdBytes, StandardCharsets.UTF_8).trim()
        if (deviceId.isEmpty() || deviceId == localDeviceId) return

        val name = attrs["name"]?.let { String(it, StandardCharsets.UTF_8).trim() }
            ?.takeIf { it.isNotEmpty() } ?: info.serviceName
        val platform = attrs["platform"]?.let { String(it, StandardCharsets.UTF_8).trim() }
            ?.takeIf { it.isNotEmpty() } ?: "unknown"
        val proto = attrs["proto"]?.let { String(it, StandardCharsets.UTF_8).trim().toUIntOrNull() } ?: 1u

        val host: InetAddress? = if (Build.VERSION.SDK_INT >= 34) {
            info.hostAddresses.firstOrNull { it is Inet4Address }
                ?: info.hostAddresses.firstOrNull()
                ?: info.host
        } else {
            info.host
        }
        val rawIp = host?.hostAddress ?: return
        val port = info.port
        if (port <= 0) return

        val addrStr = if (host is Inet4Address) {
            "$rawIp:$port"
        } else {
            val cleanIp = rawIp.substringBefore('%')
            "[$cleanIp]:$port"
        }
        serviceNameToDeviceId[info.serviceName] = deviceId
        onPeerResolved(deviceId, name, platform, proto, listOf(addrStr))
    }
}
