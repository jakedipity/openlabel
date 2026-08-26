package co.dipity.openlabel

import android.Manifest
import android.app.Activity
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothSocket
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.Uri
import android.os.Build
import android.os.SystemClock
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.app.ActivityCompat
import java.io.InputStream
import java.io.OutputStream
import java.util.UUID

/**
 * Native shim the Rust core calls over JNI. All methods are @JvmStatic so the Rust
 * side invokes them as static methods on `co/dipity/openlabel/OpenLabelBridge`.
 *
 * The socket and its streams live here; the Rust `BtTransport` is stateless and just
 * calls [write]/[read]/[close]. The SVG picker runs the opposite direction: [pickSvg]
 * launches a Storage Access Framework intent, copies the chosen file into cacheDir,
 * and reports the path back to Rust via [nativeOnSvgPicked].
 *
 * Wire-up: call [init] from the app's Activity `onCreate` (before it is STARTED, so the
 * ActivityResultLauncher can be registered).
 */
object OpenLabelBridge {
  private const val TAG = "OpenLabelBridge"

  /** Standard Serial Port Profile UUID. The P21 exposes RFCOMM by channel; we supply
   * the SPP UUID ourselves, with a raw channel-1 reflection fallback. */
  private val SPP_UUID: UUID = UUID.fromString("00001101-0000-1000-8000-00805F9B34FB")

  private var appContext: Context? = null
  private var activity: Activity? = null
  private var svgPicker: ActivityResultLauncher<Array<String>>? = null

  private var socket: BluetoothSocket? = null
  private var input: InputStream? = null
  private var output: OutputStream? = null
  private var connectedMac: String? = null

  /** Guards the socket and its streams. Rust drives connect/write/read/close from
   * background threads, and a print or status exchange must not interleave with another
   * operation on the single shared socket. */
  private val connectionLock = Any()

  /** Unpaired devices found by the current discovery scan, mac -> name (insertion order). */
  private val discovered = java.util.Collections.synchronizedMap(LinkedHashMap<String, String>())
  private var discoveryReceiver: BroadcastReceiver? = null

  /** Rust JNI export (implemented in openlabel_core::android). */
  @JvmStatic
  external fun nativeOnSvgPicked(path: String)

  fun init(activity: ComponentActivity) {
    this.activity = activity
    this.appContext = activity.applicationContext

    svgPicker =
      activity.registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri != null) {
          val path = copyToCache(uri)
          if (path != null) {
            nativeOnSvgPicked(path)
          }
        }
      }

    requestBluetoothPermissions(activity)
  }

  private fun requestBluetoothPermissions(activity: Activity) {
    // minSdk 31: modern permission model only.
    val permissions = arrayOf(Manifest.permission.BLUETOOTH_CONNECT, Manifest.permission.BLUETOOTH_SCAN)
    ActivityCompat.requestPermissions(activity, permissions, 1001)
  }

  private fun adapter(): BluetoothAdapter? {
    val context = appContext ?: return null
    val manager = context.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager
    return manager?.adapter
  }

  @JvmStatic
  fun cacheDir(): String {
    return appContext?.cacheDir?.absolutePath ?: ""
  }

  @JvmStatic
  fun listBondedDevices(): Array<String> {
    val adapter = adapter() ?: return emptyArray()
    return try {
      adapter.bondedDevices.map { "${it.name}\t${it.address}" }.toTypedArray()
    } catch (error: SecurityException) {
      Log.w(TAG, "missing BLUETOOTH_CONNECT permission", error)
      emptyArray()
    }
  }

  /** Starts a Bluetooth Classic discovery scan; found devices accumulate in [discovered]
   * and are read via [discoveredDevices]. Returns whether the scan started. */
  @JvmStatic
  fun startDiscovery(): Boolean {
    val adapter = adapter() ?: return false
    registerDiscoveryReceiver()
    synchronized(discovered) { discovered.clear() }
    return try {
      if (adapter.isDiscovering) adapter.cancelDiscovery()
      adapter.startDiscovery()
    } catch (error: SecurityException) {
      Log.w(TAG, "missing BLUETOOTH_SCAN permission", error)
      false
    }
  }

  @JvmStatic
  fun discoveredDevices(): Array<String> {
    synchronized(discovered) {
      return discovered.entries.map { "${it.value}\t${it.key}" }.toTypedArray()
    }
  }

  const val PAIR_FAILED = 0
  const val PAIR_BONDING = 1
  const val PAIR_BONDED = 2

  /** Initiates system pairing with [mac]. Returns [PAIR_BONDED] if the device is already
   * bonded, [PAIR_BONDING] if the OS pairing prompt was raised (bonding completes
   * asynchronously — poll [isBonded]), or [PAIR_FAILED]. */
  @JvmStatic
  fun pair(mac: String): Int {
    val adapter = adapter() ?: return PAIR_FAILED
    return try {
      val device = adapter.getRemoteDevice(mac)
      adapter.cancelDiscovery()
      when {
        device.bondState == BluetoothDevice.BOND_BONDED -> PAIR_BONDED
        device.createBond() -> PAIR_BONDING
        else -> PAIR_FAILED
      }
    } catch (error: Exception) {
      Log.e(TAG, "pair failed", error)
      PAIR_FAILED
    }
  }

  /** Whether [mac] is currently bonded to this phone. */
  @JvmStatic
  fun isBonded(mac: String): Boolean {
    val adapter = adapter() ?: return false
    return try {
      adapter.getRemoteDevice(mac).bondState == BluetoothDevice.BOND_BONDED
    } catch (error: Exception) {
      Log.w(TAG, "bond state failed", error)
      false
    }
  }

  private fun registerDiscoveryReceiver() {
    if (discoveryReceiver != null) return
    val context = appContext ?: return
    val receiver =
      object : BroadcastReceiver() {
        override fun onReceive(ctx: Context, intent: Intent) {
          if (intent.action != BluetoothDevice.ACTION_FOUND) return
          val device: BluetoothDevice? =
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
              intent.getParcelableExtra(BluetoothDevice.EXTRA_DEVICE, BluetoothDevice::class.java)
            } else {
              @Suppress("DEPRECATION")
              intent.getParcelableExtra(BluetoothDevice.EXTRA_DEVICE)
            }
          device ?: return
          try {
            val name = device.name ?: "(unknown)"
            synchronized(discovered) { discovered[device.address] = name }
          } catch (error: SecurityException) {
            Log.w(TAG, "missing BLUETOOTH_CONNECT for device name", error)
          }
        }
      }
    context.registerReceiver(receiver, IntentFilter(BluetoothDevice.ACTION_FOUND))
    discoveryReceiver = receiver
  }

  /** Opens (or reuses) a persistent RFCOMM connection to [mac]. The socket is kept open
   * across operations; an already-open connection to the same device is reused so the
   * printer stays connected rather than reconnecting per operation. */
  @JvmStatic
  fun connect(mac: String): Boolean = synchronized(connectionLock) {
    val existing = socket
    if (existing != null && existing.isConnected && connectedMac == mac) {
      return true
    }
    val adapter = adapter() ?: return false
    closeLocked()
    return try {
      val device = adapter.getRemoteDevice(mac)
      adapter.cancelDiscovery()
      val opened =
        try {
          val socket = device.createRfcommSocketToServiceRecord(SPP_UUID)
          socket.connect()
          Log.i(TAG, "connected to $mac over the SPP service record")
          socket
        } catch (primary: Exception) {
          Log.w(TAG, "SPP UUID connect failed, trying channel-1 reflection", primary)
          val fallback =
            device.javaClass
              .getMethod("createRfcommSocket", Int::class.javaPrimitiveType)
              .invoke(device, 1) as BluetoothSocket
          fallback.connect()
          Log.i(TAG, "connected to $mac over raw channel 1")
          fallback
        }
      socket = opened
      input = opened.inputStream
      output = opened.outputStream
      connectedMac = mac
      true
    } catch (error: Exception) {
      Log.e(TAG, "connect failed", error)
      closeLocked()
      false
    }
  }

  /** Writes [bytes] to the printer, returning whether the write succeeded. Returns false
   * (rather than throwing across JNI) when not connected or the write fails. */
  @JvmStatic
  fun write(bytes: ByteArray): Boolean = synchronized(connectionLock) {
    val stream = output ?: return false
    return try {
      // Clear any bytes left over from a previous exchange (e.g. a printer status frame
      // sent after a print completes) so this command's response isn't read misaligned.
      drainInput()
      logOutgoing(bytes)
      stream.write(bytes)
      stream.flush()
      true
    } catch (error: Exception) {
      Log.e(TAG, "write failed", error)
      false
    }
  }

  /** Logs the ASCII command header (SIZE/GAP/DENSITY/… up to the raw bitmap) so the
   * exact values sent to the printer are visible via `adb logcat OpenLabelBridge:*`. */
  private fun logOutgoing(bytes: ByteArray) {
    val n = minOf(bytes.size, 120)
    val text = String(bytes, 0, n, Charsets.US_ASCII)
      .replace("", "<ESC>")
      .replace("\r", "\\r")
      .replace("\n", "\\n ")
    Log.i(TAG, "TX(${bytes.size}B): $text")
  }

  /** Discards any currently-buffered input without blocking. */
  private fun drainInput() {
    val stream = input ?: return
    try {
      val buffer = ByteArray(256)
      while (stream.available() > 0) {
        val count = stream.read(buffer, 0, minOf(buffer.size, stream.available()))
        if (count <= 0) break
      }
    } catch (error: Exception) {
      Log.w(TAG, "drainInput failed", error)
    }
  }

  /** Reads up to [max] bytes, returning whatever arrives before [timeoutMs]. Returns an
   * empty array on timeout so a stalled read can never wedge the Rust caller. */
  @JvmStatic
  fun read(max: Int, timeoutMs: Int): ByteArray = synchronized(connectionLock) {
    val stream = input ?: return ByteArray(0)
    val deadline = SystemClock.uptimeMillis() + timeoutMs
    try {
      while (stream.available() == 0 && SystemClock.uptimeMillis() < deadline) {
        Thread.sleep(10)
      }
      val ready = minOf(max, stream.available())
      if (ready <= 0) {
        Log.w(TAG, "RX: nothing within ${timeoutMs}ms")
        return ByteArray(0)
      }
      val buffer = ByteArray(ready)
      val read = stream.read(buffer, 0, ready)
      if (read <= 0) return ByteArray(0)
      val received = buffer.copyOf(read)
      Log.i(TAG, "RX(${read}B): ${received.joinToString(" ") { "%02x".format(it) }}")
      return received
    } catch (error: Exception) {
      Log.e(TAG, "read failed", error)
      return ByteArray(0)
    }
  }

  @JvmStatic
  fun close() = synchronized(connectionLock) { closeLocked() }

  /** Closes the socket and clears connection state. The caller must hold [connectionLock]. */
  private fun closeLocked() {
    try {
      input?.close()
      output?.close()
      socket?.close()
    } catch (error: Exception) {
      Log.w(TAG, "close failed", error)
    } finally {
      input = null
      output = null
      socket = null
      connectedMac = null
    }
  }

  @JvmStatic
  fun pickSvg() {
    val launcher = svgPicker
    if (launcher == null) {
      Log.e(TAG, "pickSvg before init")
      return
    }
    activity?.runOnUiThread {
      // image/svg+xml is not universally reported; accept any type and rely on the
      // .svg the user selects.
      launcher.launch(arrayOf("image/svg+xml", "*/*"))
    }
  }

  private fun copyToCache(uri: Uri): String? {
    val context = appContext ?: return null
    return try {
      val target = java.io.File(context.cacheDir, "selected.svg")
      context.contentResolver.openInputStream(uri)?.use { source ->
        target.outputStream().use { sink -> source.copyTo(sink) }
      }
      target.absolutePath
    } catch (error: Exception) {
      Log.e(TAG, "copyToCache failed", error)
      null
    }
  }
}
