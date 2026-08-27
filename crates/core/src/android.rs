//! JNI bridge between the Rust core and the Kotlin `OpenLabelBridge` shim.
//!
//! Direction Rust -> Kotlin (this module calls into Kotlin): list bonded devices,
//! discover/pair, connect an RFCOMM socket, read/write bytes, close, and launch the SVG
//! picker. Direction Kotlin -> Rust:
//! [`Java_co_dipity_openlabel_OpenLabelBridge_nativeOnSvgPicked`] receives the cached
//! path of a file the user picked via the Storage Access Framework.
//!
//! The Java VM and Android `Context` come from [`ndk_context::android_context`] — the
//! handle the Dioxus/winit Android bootstrap initializes. Each call batch attaches the
//! current thread with `JavaVM::attach_current_thread`.
//!
//! Class resolution: these calls run on Rust-created threads (the Dioxus runtime), where
//! JNI `FindClass` uses the *system* classloader and cannot see app classes. So the
//! bridge `Class` is loaded once through the Android `Context`'s classloader and cached
//! as a global ref (see [`bridge_class`]).

use std::sync::{Mutex, OnceLock};

use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JObjectArray, JString, JValue};
use jni::{AttachGuard, JNIEnv, JavaVM};

use crate::{BtTransport, DeviceInfo, Error, Result};

/// Fully-qualified (dotted) name of the Kotlin bridge, for `ClassLoader.loadClass`.
const BRIDGE_CLASS: &str = "co.dipity.openlabel.OpenLabelBridge";

/// Cached JVM handle. Stored so [`attach`] can return a guard borrowing a `'static`
/// `JavaVM` rather than a temporary.
static JAVA_VM: OnceLock<JavaVM> = OnceLock::new();

/// Cached `Class` for the Kotlin bridge, resolved via the app classloader (see module docs).
static BRIDGE_CLASS_REF: OnceLock<GlobalRef> = OnceLock::new();

/// Path of the most recently picked SVG, set from Kotlin via [`nativeOnSvgPicked`].
static PICKED_SVG: Mutex<Option<String>> = Mutex::new(None);

fn jni_error(context: &str, error: jni::errors::Error) -> Error {
    Error::Transport(format!("{context}: {error}"))
}

fn java_vm() -> Result<&'static JavaVM> {
    if let Some(vm) = JAVA_VM.get() {
        return Ok(vm);
    }
    let context = ndk_context::android_context();
    let vm = unsafe { JavaVM::from_raw(context.vm().cast()) }
        .map_err(|error| jni_error("acquire JavaVM", error))?;
    JAVA_VM.set(vm).ok();
    Ok(JAVA_VM.get().expect("JavaVM just set"))
}

/// Attaches the current thread to the JVM for a batch of JNI calls.
fn attach() -> Result<AttachGuard<'static>> {
    java_vm()?
        .attach_current_thread()
        .map_err(|error| jni_error("attach thread", error))
}

/// Loads the bridge `Class` through the Android `Context`'s classloader and caches it.
/// `Context`/`ClassLoader` are framework classes, so they resolve on any thread; only
/// the app's own classes need the app classloader.
fn ensure_bridge_class(env: &mut JNIEnv) -> Result<()> {
    if BRIDGE_CLASS_REF.get().is_some() {
        return Ok(());
    }
    let android_context = ndk_context::android_context();
    let context = unsafe { JObject::from_raw(android_context.context().cast()) };
    let loader = env
        .call_method(&context, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])
        .map_err(|error| jni_error("getClassLoader", error))?
        .l()
        .map_err(|error| jni_error("classLoader object", error))?;
    let name = env
        .new_string(BRIDGE_CLASS)
        .map_err(|error| jni_error("class name", error))?;
    let class = env
        .call_method(
            &loader,
            "loadClass",
            "(Ljava/lang/String;)Ljava/lang/Class;",
            &[JValue::Object(&name)],
        )
        .map_err(|error| jni_error("loadClass", error))?
        .l()
        .map_err(|error| jni_error("class object", error))?;
    let global = env
        .new_global_ref(&class)
        .map_err(|error| jni_error("class global ref", error))?;
    BRIDGE_CLASS_REF.set(global).ok();
    Ok(())
}

/// Returns the cached bridge `Class` (a global ref usable as a `call_static_method`
/// class descriptor), resolving it on first use.
fn bridge_class(env: &mut JNIEnv) -> Result<&'static GlobalRef> {
    ensure_bridge_class(env)?;
    Ok(BRIDGE_CLASS_REF.get().expect("bridge class cached"))
}

/// Calls a Kotlin method returning `String[]` of `"name\tmac"` entries and parses them
/// into [`DeviceInfo`]. Entries without a tab are skipped.
fn call_device_array(method: &str) -> Result<Vec<DeviceInfo>> {
    let mut env = attach()?;
    let class = bridge_class(&mut env)?;
    let result = env
        .call_static_method(class, method, "()[Ljava/lang/String;", &[])
        .map_err(|error| jni_error(method, error))?;
    let array: JObjectArray = result
        .l()
        .map_err(|error| jni_error("device array", error))?
        .into();

    let length = env
        .get_array_length(&array)
        .map_err(|error| jni_error("device array length", error))?;

    let mut devices = Vec::with_capacity(length as usize);
    for index in 0..length {
        let element = env
            .get_object_array_element(&array, index)
            .map_err(|error| jni_error("device entry", error))?;
        let entry: String = env
            .get_string(&JString::from(element))
            .map_err(|error| jni_error("device string", error))?
            .into();
        if let Some((name, mac)) = entry.split_once('\t') {
            devices.push(DeviceInfo {
                name: name.to_owned(),
                mac: mac.to_owned(),
            });
        }
    }
    Ok(devices)
}

/// Lists devices already paired to this phone.
pub fn list_bonded_devices() -> Result<Vec<DeviceInfo>> {
    call_device_array("listBondedDevices")
}

/// Lists unpaired devices found by the most recent [`start_discovery`] scan.
pub fn discovered_devices() -> Result<Vec<DeviceInfo>> {
    call_device_array("discoveredDevices")
}

/// Starts a Bluetooth Classic discovery scan. Found devices accumulate on the Kotlin
/// side; poll [`discovered_devices`]. Returns whether the scan started.
pub fn start_discovery() -> Result<bool> {
    let mut env = attach()?;
    let class = bridge_class(&mut env)?;
    env.call_static_method(class, "startDiscovery", "()Z", &[])
        .map_err(|error| jni_error("startDiscovery", error))?
        .z()
        .map_err(|error| jni_error("startDiscovery result", error))
}

/// Outcome of a [`pair`] request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bond {
    /// The device was already bonded to this phone.
    Bonded,
    /// The OS pairing prompt was raised; bonding completes asynchronously (poll
    /// [`is_bonded`]).
    Bonding,
    Failed,
}

/// Initiates system pairing (bonding) with `mac`. Once bonded, the device appears in
/// [`list_bonded_devices`].
pub fn pair(mac: &str) -> Result<Bond> {
    let mut env = attach()?;
    let class = bridge_class(&mut env)?;
    let mac_arg = env
        .new_string(mac)
        .map_err(|error| jni_error("mac string", error))?;
    let code = env
        .call_static_method(
            class,
            "pair",
            "(Ljava/lang/String;)I",
            &[JValue::Object(&mac_arg)],
        )
        .map_err(|error| jni_error("pair", error))?
        .i()
        .map_err(|error| jni_error("pair result", error))?;
    Ok(match code {
        2 => Bond::Bonded,
        1 => Bond::Bonding,
        _ => Bond::Failed,
    })
}

/// Whether `mac` is currently bonded to this phone.
pub fn is_bonded(mac: &str) -> Result<bool> {
    let mut env = attach()?;
    let class = bridge_class(&mut env)?;
    let mac_arg = env
        .new_string(mac)
        .map_err(|error| jni_error("mac string", error))?;
    env.call_static_method(
        class,
        "isBonded",
        "(Ljava/lang/String;)Z",
        &[JValue::Object(&mac_arg)],
    )
    .map_err(|error| jni_error("isBonded", error))?
    .z()
    .map_err(|error| jni_error("isBonded result", error))
}

/// Why the bridge last refused or failed a connection, empty when it has nothing to add.
fn last_connect_error(env: &mut JNIEnv) -> Result<String> {
    let class = bridge_class(env)?;
    let result = env
        .call_static_method(class, "lastConnectError", "()Ljava/lang/String;", &[])
        .map_err(|error| jni_error("lastConnectError", error))?;
    let reason: JString = result
        .l()
        .map_err(|error| jni_error("lastConnectError result", error))?
        .into();
    let value: String = env
        .get_string(&reason)
        .map_err(|error| jni_error("lastConnectError string", error))?
        .into();
    Ok(value)
}

/// Opens an RFCOMM socket to the printer at `mac` (SPP UUID, with a channel-1
/// reflection fallback handled on the Kotlin side). On success returns a
/// [`BtTransport`] backed by the singleton socket.
pub fn connect(mac: &str) -> Result<JniTransport> {
    let mut env = attach()?;
    let class = bridge_class(&mut env)?;
    let mac_arg = env
        .new_string(mac)
        .map_err(|error| jni_error("mac string", error))?;
    let connected = env
        .call_static_method(
            class,
            "connect",
            "(Ljava/lang/String;)Z",
            &[JValue::Object(&mac_arg)],
        )
        .map_err(|error| jni_error("connect", error))?
        .z()
        .map_err(|error| jni_error("connect result", error))?;

    if connected {
        Ok(JniTransport { _private: () })
    } else {
        // The bridge refuses a device that does not advertise SPP, so the reason is usually
        // more useful than the failure itself.
        let reason = last_connect_error(&mut env).unwrap_or_default();
        if reason.is_empty() {
            Err(Error::Transport(format!("could not connect to {mac}")))
        } else {
            Err(Error::Transport(reason))
        }
    }
}

/// Returns the app's cache directory (`Context.getCacheDir()`), a writable path the
/// app extracts bundled fonts into.
pub fn cache_dir() -> Result<String> {
    let mut env = attach()?;
    let class = bridge_class(&mut env)?;
    let result = env
        .call_static_method(class, "cacheDir", "()Ljava/lang/String;", &[])
        .map_err(|error| jni_error("cacheDir", error))?;
    let path: JString = result
        .l()
        .map_err(|error| jni_error("cacheDir result", error))?
        .into();
    let value: String = env
        .get_string(&path)
        .map_err(|error| jni_error("cacheDir string", error))?
        .into();
    Ok(value)
}

/// Launches the Storage Access Framework picker. The result arrives asynchronously via
/// [`nativeOnSvgPicked`]; poll [`take_picked_svg_path`] on subsequent renders.
pub fn pick_svg() -> Result<()> {
    let mut env = attach()?;
    let class = bridge_class(&mut env)?;
    env.call_static_method(class, "pickSvg", "()V", &[])
        .map_err(|error| jni_error("pickSvg", error))?;
    Ok(())
}

/// Returns and clears the path of the last SVG the user picked, if any.
pub fn take_picked_svg_path() -> Option<String> {
    PICKED_SVG.lock().ok().and_then(|mut slot| slot.take())
}

/// Closes the persistent socket. The connection is held open across operations (so the
/// printer shows a steady "connected" state, like the OEM app); call this to drop it,
/// e.g. when the user deselects the device.
pub fn disconnect() -> Result<()> {
    let mut env = attach()?;
    let class = bridge_class(&mut env)?;
    env.call_static_method(class, "close", "()V", &[])
        .map_err(|error| jni_error("close", error))?;
    Ok(())
}

/// [`BtTransport`] over the `OpenLabelBridge` socket. All methods are static JNI calls;
/// the socket lives on the Kotlin side and stays open across operations. Dropping this
/// handle does **not** close the socket — call [`disconnect`] to do that.
pub struct JniTransport {
    _private: (),
}

impl BtTransport for JniTransport {
    fn write(&self, bytes: &[u8]) -> Result<()> {
        let mut env = attach()?;
        let class = bridge_class(&mut env)?;
        let array = env
            .byte_array_from_slice(bytes)
            .map_err(|error| jni_error("write buffer", error))?;
        let wrote = env
            .call_static_method(class, "write", "([B)Z", &[JValue::Object(&array)])
            .map_err(|error| jni_error("write", error))?
            .z()
            .map_err(|error| jni_error("write result", error))?;
        if wrote {
            Ok(())
        } else {
            Err(Error::Transport("socket write failed".to_owned()))
        }
    }

    fn read(&self, max: usize) -> Result<Vec<u8>> {
        const TIMEOUT_MS: i32 = 2000;
        let mut env = attach()?;
        let class = bridge_class(&mut env)?;
        let result = env
            .call_static_method(
                class,
                "read",
                "(II)[B",
                &[JValue::Int(max as i32), JValue::Int(TIMEOUT_MS)],
            )
            .map_err(|error| jni_error("read", error))?;
        let array: JByteArray = result
            .l()
            .map_err(|error| jni_error("read result", error))?
            .into();
        env.convert_byte_array(&array)
            .map_err(|error| jni_error("read bytes", error))
    }
}

/// Kotlin -> Rust callback: records the cache path of a picked SVG.
///
/// # Safety
/// Called by the JVM with valid JNI parameters.
#[no_mangle]
pub extern "system" fn Java_co_dipity_openlabel_OpenLabelBridge_nativeOnSvgPicked<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    path: JString<'local>,
) {
    if let Ok(path) = env.get_string(&path) {
        let path: String = path.into();
        if let Ok(mut slot) = PICKED_SVG.lock() {
            *slot = Some(path);
        }
    }
}
