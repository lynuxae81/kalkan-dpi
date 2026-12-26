//! JNI bridge for `io.kalkan.dpi.core.NativeCore` (Kotlin `object` with `@JvmStatic external fun`).
//!
//! All entry points catch panics so a bug in the engine can never unwind into the JVM.

use dpi_core::net::{NoProtect, Protector, SocketProtector};
use dpi_core::{DnsConfig, Engine, EngineConfig, Prober, Strategy};
use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jint, jlong, jstring, JNI_FALSE, JNI_TRUE};
use jni::{JNIEnv, JavaVM};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::runtime::Runtime;

/// One small multi-threaded runtime for the whole process: two workers are plenty for a
/// phone and keep wake-ups (battery) low.
fn runtime() -> &'static Runtime {
    static RT: OnceLock<Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("kalkan-rt")
            .enable_all()
            .build()
            .expect("tokio runtime")
    })
}

fn init_logging() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        #[cfg(target_os = "android")]
        android_logger::init_once(android_logger::Config::default().with_tag("KalkanCore").with_max_level(log::LevelFilter::Info));
    });
}

static LAST_ERROR: Mutex<String> = Mutex::new(String::new());

fn set_error(msg: impl Into<String>) {
    let msg = msg.into();
    log::error!("{msg}");
    if let Ok(mut e) = LAST_ERROR.lock() {
        *e = msg;
    }
}

/// Calls `VpnService.protect(int)` on the Kotlin service.
struct JavaProtector {
    vm: JavaVM,
    service: GlobalRef,
}

impl SocketProtector for JavaProtector {
    fn protect(&self, fd: i32) -> bool {
        let Ok(mut env) = self.vm.attach_current_thread_as_daemon() else { return false };
        let ok = env
            .call_method(self.service.as_obj(), "protect", "(I)Z", &[JValue::Int(fd)])
            .and_then(|v| v.z())
            .unwrap_or(false);
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
            return false;
        }
        ok
    }
}

fn jstr(env: &mut JNIEnv, s: &JString) -> Result<String, String> {
    env.get_string(s).map(|s| s.into()).map_err(|e| format!("invalid Java string: {e}"))
}

fn to_jstring(env: &mut JNIEnv, s: &str) -> jstring {
    env.new_string(s).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

fn guard<T>(default: T, f: impl FnOnce() -> T) -> T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(v) => v,
        Err(_) => {
            set_error("native panic");
            default
        }
    }
}

#[cfg(unix)]
type OwnedTun = std::os::fd::OwnedFd;
#[cfg(not(unix))]
type OwnedTun = ();

/// Takes ownership of the fd immediately so it is closed on every error path.
fn own_fd(fd: i32) -> Option<OwnedTun> {
    #[cfg(unix)]
    {
        use std::os::fd::FromRawFd;
        (fd >= 0).then(|| unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) })
    }
    #[cfg(not(unix))]
    {
        (fd >= 0).then_some(())
    }
}

#[cfg(unix)]
fn start_engine(fd: OwnedTun, cfg: EngineConfig, protector: Protector) -> Result<Engine, String> {
    let rt = runtime();
    let _enter = rt.enter(); // AsyncFd registration needs the reactor
    let device = dpi_core::device::TunDevice::from_owned(fd).map_err(|e| format!("tun fd: {e}"))?;
    Engine::start(rt.handle(), device, cfg, protector).map_err(|e| format!("engine: {e}"))
}

#[cfg(not(unix))]
fn start_engine(_fd: OwnedTun, _cfg: EngineConfig, _protector: Protector) -> Result<Engine, String> {
    Err("TUN devices are only supported on unix platforms".into())
}

/// Starts the tunnel. Takes ownership of `tun_fd`. Returns an opaque handle (0 on error,
/// see `nativeLastError`).
#[no_mangle]
pub extern "system" fn Java_io_kalkan_dpi_core_NativeCore_nativeStart<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    tun_fd: jint,
    config_json: JString<'l>,
    vpn_service: JObject<'l>,
) -> jlong {
    init_logging();
    guard(0, || {
        let Some(tun) = own_fd(tun_fd) else {
            set_error("invalid tun fd");
            return 0;
        };
        let json = match jstr(&mut env, &config_json) {
            Ok(j) => j,
            Err(e) => {
                set_error(e);
                return 0;
            }
        };
        let cfg = match EngineConfig::from_json(&json) {
            Ok(c) => c,
            Err(e) => {
                set_error(format!("config: {e}"));
                return 0;
            }
        };
        let protector: Protector = if vpn_service.is_null() {
            Arc::new(NoProtect)
        } else {
            match (env.get_java_vm(), env.new_global_ref(&vpn_service)) {
                (Ok(vm), Ok(service)) => Arc::new(JavaProtector { vm, service }),
                _ => {
                    set_error("could not create protector");
                    return 0;
                }
            }
        };
        match start_engine(tun, cfg, protector) {
            Ok(engine) => Box::into_raw(Box::new(engine)) as jlong,
            Err(e) => {
                set_error(e);
                0
            }
        }
    })
}

#[no_mangle]
pub extern "system" fn Java_io_kalkan_dpi_core_NativeCore_nativeStop(_env: JNIEnv, _class: JClass, handle: jlong) {
    guard((), || {
        if handle != 0 {
            let engine = unsafe { Box::from_raw(handle as *mut Engine) };
            engine.stop();
        }
    })
}

#[no_mangle]
pub extern "system" fn Java_io_kalkan_dpi_core_NativeCore_nativeIsRunning(_env: JNIEnv, _class: JClass, handle: jlong) -> jboolean {
    guard(JNI_FALSE, || {
        if handle == 0 {
            return JNI_FALSE;
        }
        let engine = unsafe { &*(handle as *const Engine) };
        if engine.is_running() {
            JNI_TRUE
        } else {
            JNI_FALSE
        }
    })
}

#[no_mangle]
pub extern "system" fn Java_io_kalkan_dpi_core_NativeCore_nativeStats<'l>(mut env: JNIEnv<'l>, _class: JClass<'l>, handle: jlong) -> jstring {
    let json = guard(String::from("{}"), || {
        if handle == 0 {
            return "{}".into();
        }
        let engine = unsafe { &*(handle as *const Engine) };
        serde_json::to_string(&engine.stats()).unwrap_or_else(|_| "{}".into())
    });
    to_jstring(&mut env, &json)
}

fn prober_for(dns: &DnsConfig) -> Result<Arc<Prober>, String> {
    // Keep one prober (and its warm DoH connection) per DNS configuration.
    static CACHE: Mutex<Option<(DnsConfig, Arc<Prober>)>> = Mutex::new(None);
    let mut cache = CACHE.lock().map_err(|_| "poisoned")?;
    if let Some((cfg, p)) = cache.as_ref() {
        if cfg == dns {
            return Ok(p.clone());
        }
    }
    let p = Arc::new(Prober::new(dns, Arc::new(NoProtect)).map_err(|e| e.to_string())?);
    *cache = Some((dns.clone(), p.clone()));
    Ok(p)
}

fn probe_json(strategy: &str, hosts: &str, dns: &str, timeout_ms: u64) -> Result<String, String> {
    let strategy: Strategy = serde_json::from_str(strategy).map_err(|e| format!("strategy: {e}"))?;
    let hosts: Vec<String> = serde_json::from_str(hosts).map_err(|e| format!("hosts: {e}"))?;
    let dns: DnsConfig = if dns.trim().is_empty() { DnsConfig::default() } else { serde_json::from_str(dns).map_err(|e| format!("dns: {e}"))? };
    let prober = prober_for(&dns)?;
    let report = runtime().block_on(prober.probe(&strategy, &hosts, Duration::from_millis(timeout_ms.max(1000))));
    serde_json::to_string(&report).map_err(|e| e.to_string())
}

/// Blocking: tests one strategy against the hosts. Call from a background thread.
/// The app process is excluded from the VPN, so probes measure the raw network.
#[no_mangle]
pub extern "system" fn Java_io_kalkan_dpi_core_NativeCore_nativeProbe<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    strategy_json: JString<'l>,
    hosts_json: JString<'l>,
    dns_json: JString<'l>,
    timeout_ms: jlong,
) -> jstring {
    init_logging();
    let result = guard(Err("native panic".to_string()), || {
        let s = jstr(&mut env, &strategy_json)?;
        let h = jstr(&mut env, &hosts_json)?;
        let d = jstr(&mut env, &dns_json)?;
        probe_json(&s, &h, &d, timeout_ms.max(0) as u64)
    });
    let json = match result {
        Ok(j) => j,
        Err(e) => serde_json::json!({ "error": e }).to_string(),
    };
    to_jstring(&mut env, &json)
}

/// Validates a strategy JSON. Returns an empty string when valid, else the error.
#[no_mangle]
pub extern "system" fn Java_io_kalkan_dpi_core_NativeCore_nativeValidateStrategy<'l>(mut env: JNIEnv<'l>, _class: JClass<'l>, json: JString<'l>) -> jstring {
    let msg = match jstr(&mut env, &json) {
        Ok(s) => match serde_json::from_str::<Strategy>(&s) {
            Ok(_) => String::new(),
            Err(e) => e.to_string(),
        },
        Err(e) => e,
    };
    to_jstring(&mut env, &msg)
}

#[no_mangle]
pub extern "system" fn Java_io_kalkan_dpi_core_NativeCore_nativeLastError<'l>(mut env: JNIEnv<'l>, _class: JClass<'l>) -> jstring {
    let msg = LAST_ERROR.lock().map(|e| e.clone()).unwrap_or_default();
    to_jstring(&mut env, &msg)
}

#[no_mangle]
pub extern "system" fn Java_io_kalkan_dpi_core_NativeCore_nativeVersion<'l>(mut env: JNIEnv<'l>, _class: JClass<'l>) -> jstring {
    to_jstring(&mut env, dpi_core::VERSION)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_json_reports_input_errors() {
        assert!(probe_json("{bad", "[]", "", 1000).unwrap_err().starts_with("strategy"));
        assert!(probe_json("{}", "nope", "", 1000).unwrap_err().starts_with("hosts"));
        assert!(probe_json("{}", "[]", r#"{"provider":"nope"}"#, 1000).is_err());
        // Empty host list: valid, empty report, no network needed.
        let r = probe_json(r#"{"mode":"split","positions":[1]}"#, "[]", "", 1000).unwrap();
        assert!(r.contains("\"total\":0"));
    }

    /// The shape and position syntax written by the app's strategy editor (`StrategyForm.toParams`).
    #[test]
    fn editor_strategies_parse() {
        for pos in ["1", "sni", "SNI+2", "host-1", "sni_mid", "host_mid", "mid", "sni_end-1", "host_end", "end"] {
            let json = serde_json::json!({
                "mode": "disoob", "positions": [pos], "delay_ms": 1000, "tls_record_split": pos, "disorder_ttl": 255,
                "http": { "header_mixcase": true, "domain_mixcase": false, "remove_space": true }
            });
            let s: Strategy = serde_json::from_value(json).unwrap_or_else(|e| panic!("{pos}: {e}"));
            assert_eq!(s.positions.len(), 1);
            assert!(s.http.header_mixcase && s.http.remove_space);
        }
        for mode in ["none", "split", "disorder", "oob", "disoob"] {
            serde_json::from_value::<Strategy>(serde_json::json!({ "mode": mode })).unwrap();
        }
    }

    /// Every profile shipped in the Android assets must be accepted by the engine.
    #[test]
    fn shipped_strategies_parse() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../android/app/src/main/assets/strategies.json");
        let Ok(text) = std::fs::read_to_string(path) else {
            eprintln!("strategies.json not present yet, skipping");
            return;
        };
        let v: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
        let profiles = v["profiles"].as_array().expect("profiles array");
        assert!(profiles.len() >= 10);
        for p in profiles {
            let id = p["id"].as_str().expect("id");
            serde_json::from_value::<Strategy>(p["params"].clone()).unwrap_or_else(|e| panic!("profile {id}: {e}"));
        }
        let targets = v["targets"].as_array().expect("targets");
        assert!(!targets.is_empty());
    }
}
