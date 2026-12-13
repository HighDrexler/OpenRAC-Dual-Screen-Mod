//! ReRAC's dual screen companion, fed from OpenRAC.
//!
//! The mod's C++ side (src/mod.cpp) calls the `ds_*` functions on the game's thread; ReRAC's Java companion
//! (java/) calls the natives in [`register`] on Android's main thread. They share [`WHEEL`] and the input
//! requests below, as ReRAC's `android.rs` shares them between its engine and its activity.

mod disc;
mod gc;
mod mem;
mod menu;
mod prims;
mod wheel;

use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jintArray, jlong, jstring};
use jni::{JNIEnv, NativeMethod};
use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

#[macro_export]
macro_rules! log {
    ($($t:tt)*) => { crate::android_log(&format!($($t)*)) };
}

extern "C" {
    fn __android_log_write(prio: i32, tag: *const c_char, text: *const c_char) -> i32;
}

pub(crate) fn android_log(text: &str) {
    let text = std::ffi::CString::new(text.replace('\0', " ")).unwrap_or_default();
    unsafe { __android_log_write(4, c"openrac-dual-screen".as_ptr(), text.as_ptr()) };
}

const PLAY_PLAYING: i32 = 3;
const PLAY_SCENE: i32 = 4;
const PLAY_MENU: i32 = 5;

/// Going Commando's companion (crate::gc), when the game is rac2.
static GC: Mutex<Option<gc::Gc>> = Mutex::new(None);
fn is_rac2() -> bool { GC.lock().map_or(false, |g| g.is_some()) }
static WHEEL: OnceLock<Mutex<wheel::WheelState>> = OnceLock::new();
fn wheel_state() -> std::sync::MutexGuard<'static, wheel::WheelState> {
    WHEEL.get_or_init(|| Mutex::new(wheel::WheelState::default())).lock().unwrap_or_else(|e| e.into_inner())
}

static SECONDARY: AtomicBool = AtomicBool::new(false);
static MENU_VISIBLE: AtomicBool = AtomicBool::new(false);
static CROSS_IN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static QS_ASSIGN: Mutex<Option<(usize, i32)>> = Mutex::new(None);
static MENU_TOUCH: Mutex<Option<(u32, f32, f32)>> = Mutex::new(None);
static PENDING_SLOT: Mutex<Option<(usize, i32, u64)>> = Mutex::new(None);
static MENU_BUTTON: Mutex<Option<(u32, Instant)>> = Mutex::new(None);
static MAP_VIEW: Mutex<Option<wheel::MapView>> = Mutex::new(None);
static MAP_VISIBLE: AtomicBool = AtomicBool::new(true);
fn map_view() -> wheel::MapView { MAP_VIEW.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or_default() }
static PLANET: OnceLock<Option<Vec<i32>>> = OnceLock::new();

/// The game's thread's own state: the disc, the level's data and a level being read in the background.
struct Core {
    disc: Option<Arc<disc::DiscData>>,
    opening: Option<mpsc::Receiver<Option<Arc<disc::DiscData>>>>,
    level: Option<disc::Level>,
    loading: Option<(i32, mpsc::Receiver<Option<disc::Level>>)>,
}
static CORE: Mutex<Core> = Mutex::new(Core { disc: None, opening: None, level: None, loading: None });

fn clear_companion_input() {
    *MENU_TOUCH.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *MENU_BUTTON.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *PENDING_SLOT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Opens the disc image in the background. `path`: UTF-8, the image OpenRAC imported.
#[no_mangle]
pub extern "C" fn ds_open_disc(path: *const c_char) {
    if path.is_null() { return; }
    let path = unsafe { CStr::from_ptr(path) }.to_string_lossy().into_owned();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let disc = match disc::DiscData::open(&path) {
            Ok(d) => Some(Arc::new(d)),
            Err(e) => { log!("disc not read ({e:#}): no companion data"); let _ = PLANET.set(None); None }
        };
        if let Some(d) = &disc {
            log!("disc read: {path}");
            let _ = PLANET.set(d.planet().map(|t| wheel::argb(&t)).map_err(|e| log!("companion planet: {e:#}")).ok());
        }
        let _ = tx.send(disc);
    });
    CORE.lock().unwrap_or_else(|e| e.into_inner()).opening = Some(rx);
}

/// Once a game tick, on the game's thread: `memory` and `relocate` are openrac_api's, `phase` and `level` its
/// play status.
#[no_mangle]
pub extern "C" fn ds_frame(memory: *mut u8, relocate: Option<mem::Relocate>, phase: i32, level: i32) {
    let _ = std::panic::catch_unwind(|| frame(mem::Mem::new(memory, relocate), phase, level));
}

/// mod.cpp's on_frame for Going Commando.
#[no_mangle]
pub extern "C" fn ds_frame_rac2(memory: *mut u8, relocate: Option<mem::Relocate>, phase: i32, level: i32) {
    let _ = std::panic::catch_unwind(|| {
        let mem = mem::Mem::new(memory, relocate);
        let mut gc = GC.lock().unwrap_or_else(|e| e.into_inner());
        let gc = gc.get_or_insert_with(gc::Gc::new);
        let in_level = matches!(phase, PLAY_PLAYING | PLAY_SCENE | PLAY_MENU) && level >= 0;
        let request = PENDING_SLOT.lock().unwrap_or_else(|e| e.into_inner()).take();
        gc.tick(&mem, phase == PLAY_PLAYING && SECONDARY.load(Ordering::Acquire), if in_level { level } else { -1 }, request);
        // The pause list on the companion: a row's tap moves the game's cursor there, then Cross a few frames later.
        let up = gc.menu_open && in_level && SECONDARY.load(Ordering::Acquire);
        if MENU_VISIBLE.swap(up, Ordering::AcqRel) && !up { clear_companion_input(); }
        if up && !gc.menu_up { MENU_TOUCH.lock().unwrap_or_else(|e| e.into_inner()).take(); }
        if up && gc.menu_up {
            if let Some((_, row, _)) = MENU_TOUCH.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let row = row as i32;
                if (0..7).contains(&row) {
                    mem.write_u8(gc::PAUSE_CURSOR, row as u8);
                    CROSS_IN.store(4, Ordering::Relaxed);
                }
            }
            if CROSS_IN.load(Ordering::Relaxed) > 0 && CROSS_IN.fetch_sub(1, Ordering::Relaxed) == 1 {
                *MENU_BUTTON.lock().unwrap_or_else(|e| e.into_inner()) = Some((0x40, Instant::now()));
            }
        }
    });
}

/// mod.cpp, for Going Commando: there is no RaC1 disc to open, and the companion is Going Commando's.
#[no_mangle]
pub extern "C" fn ds_start_rac2(iso: *const c_char) {
    let iso = (!iso.is_null()).then(|| unsafe { std::ffi::CStr::from_ptr(iso) }.to_string_lossy().into_owned());
    GC.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(gc::Gc::new).iso = iso;
    std::panic::set_hook(Box::new(|info| {
        static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let text = info.to_string();
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        if !seen.contains(&text) { log!("panic: {text}"); seen.push(text); }
    }));
    let _ = PLANET.set(None);
}

fn frame(mem: mem::Mem, phase: i32, level: i32) {
    let mut core = CORE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(rx) = &core.opening {
        if let Ok(disc) = rx.try_recv() { core.disc = disc; core.opening = None; }
    }
    let Some(disc) = core.disc.clone() else { return };
    let in_level = matches!(phase, PLAY_PLAYING | PLAY_SCENE | PLAY_MENU) && level >= 0;
    if !in_level {
        wheel_state().disable();
        publish_menu(false, None, &mem, &disc);
        return;
    }
    // A finished background read.
    if let Some((id, rx)) = &core.loading {
        if let Ok(read) = rx.try_recv() {
            let id = *id;
            core.loading = None;
            if let Some(l) = read.filter(|l| l.id == level) {
                wheel_state().install(&l);
                *MAP_VIEW.lock().unwrap_or_else(|e| e.into_inner()) = None;
                *PENDING_SLOT.lock().unwrap_or_else(|e| e.into_inner()) = None;
                core.level = Some(l);
                log!("level {id:02}: companion data ready");
            }
        }
    }
    // Another level: read its data in the background (the disc, decompressing its core) and keep the old
    // level's off the screen meanwhile.
    if core.level.as_ref().map(|l| l.id) != Some(level) && core.loading.as_ref().map(|l| l.0) != Some(level) {
        wheel_state().disable();
        core.level = None;
        let lang = mem.i32(0x15ed88).clamp(0, 8) as u32;
        let (tx, rx) = mpsc::channel();
        let d = disc.clone();
        std::thread::spawn(move || {
            let read = d.level(level as u32, lang).map_err(|e| log!("level {level:02}: companion data not read ({e:#})")).ok();
            let _ = tx.send(read);
        });
        core.loading = Some((level, rx));
    }
    let Some(l) = core.level.as_ref() else { publish_menu(false, None, &mem, &disc); return };
    if !SECONDARY.load(Ordering::Acquire) { return; }
    // The pause menu (crate::menu): published while the game shows it; a touch on it picks the row in the
    // game's records and presses Cross.
    if publish_menu(phase == PLAY_MENU, Some(l), &mem, &disc) {
        if let Some((page, x, y)) = MENU_TOUCH.lock().unwrap_or_else(|e| e.into_inner()).take() {
            if wheel_state().menu_touch(l, &mem, page, x, y) { CROSS_IN.store(4, Ordering::Relaxed); }
        }
        if let Some((slot, item)) = QS_ASSIGN.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let gs = wheel::game_state(&mem, &disc.tables);
            wheel_state().assign_quick_select(l, &mem, &gs, slot, item);
        }
        // Cross a few frames after a touch, once the game has moved its focus.
        if CROSS_IN.load(Ordering::Relaxed) > 0 && CROSS_IN.fetch_sub(1, Ordering::Relaxed) == 1 {
            *MENU_BUTTON.lock().unwrap_or_else(|e| e.into_inner()) = Some((rc_game::pad::button::CROSS, Instant::now()));
        }
    } else {
        *MENU_TOUCH.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    let request = PENDING_SLOT.lock().unwrap_or_else(|e| e.into_inner()).take();
    wheel_state().tick(l, &disc, &mem, phase != PLAY_PLAYING, request, map_view(), MAP_VISIBLE.load(Ordering::Relaxed));
}

/// Publishes the menu (or its absence) and keeps ReRAC's `menu_visible` in step: true while it is up.
fn publish_menu(active: bool, level: Option<&disc::Level>, mem: &mem::Mem, disc: &disc::DiscData) -> bool {
    let gs = level.filter(|_| active).map(|_| wheel::game_state(mem, &disc.tables));
    let up = wheel_state().publish_menu(active, level, mem, gs.as_ref(), disc) && SECONDARY.load(Ordering::Acquire);
    if MENU_VISIBLE.swap(up, Ordering::AcqRel) && !up { clear_companion_input(); }
    up
}

/// The buttons the companion presses this pad read (ReRAC's `sample`: a footer press lasts 120 ms), as the
/// PS2 pad's 16-bit word (Start 0x800, ...). On the game's thread.
#[no_mangle]
pub extern "C" fn ds_pad_buttons() -> u32 {
    let mut menu = MENU_BUTTON.lock().unwrap_or_else(|e| e.into_inner());
    let bits = menu.filter(|(_, at)| at.elapsed().as_millis() < 120).map_or(0, |(b, _)| b);
    if bits == 0 { *menu = None; }
    bits
}

/// Registers ReRAC's companion natives on the loaded `Bridge` class. 0 when done.
#[no_mangle]
pub extern "C" fn ds_register(env: *mut jni::sys::JNIEnv, class: jni::sys::jclass) -> i32 {
    let Ok(mut env) = (unsafe { JNIEnv::from_raw(env) }) else { return 1 };
    let class = unsafe { JClass::from_raw(class) };
    let m = |name: &str, sig: &str, f: *mut c_void| NativeMethod { name: name.into(), sig: sig.into(), fn_ptr: f };
    let methods = [
        m("nativeWheel", "()Ljava/lang/String;", native_wheel as *mut c_void),
        m("nativeIcon", "(I)[I", native_icon as *mut c_void),
        m("nativePlanetIcon", "(Ljava/lang/String;)[I", native_planet_icon as *mut c_void),
        m("nativeSelect", "(IIJ)V", native_select as *mut c_void),
        m("nativeMenuMode", "()Z", native_menu_mode as *mut c_void),
        m("nativeMenuButton", "(I)V", native_menu_button as *mut c_void),
        m("nativeMenuTouch", "(JFF)V", native_menu_touch as *mut c_void),
        m("nativeQuickSelectAssign", "(II)V", native_quick_select_assign as *mut c_void),
        m("nativeMenuGesture", "(FFFFF)V", native_menu_gesture as *mut c_void),
        m("nativeCompanion", "()Ljava/lang/String;", native_companion as *mut c_void),
        m("nativeMapView", "(FFFZ)V", native_map_view as *mut c_void),
        m("nativeMapVisible", "(Z)V", native_map_visible as *mut c_void),
        m("nativeSecondary", "(Z)V", native_secondary as *mut c_void),
    ];
    match env.register_native_methods(&class, &methods) {
        Ok(()) => 0,
        Err(e) => { log!("registering the companion's natives: {e}"); 1 }
    }
}

fn int_array(env: &JNIEnv, pixels: &[i32]) -> jintArray {
    let Ok(array) = env.new_int_array(pixels.len() as i32) else { return std::ptr::null_mut() };
    if env.set_int_array_region(&array, 0, pixels).is_err() { return std::ptr::null_mut(); }
    array.into_raw()
}

extern "system" fn native_wheel(env: JNIEnv, _: JClass) -> jstring {
    let json = if is_rac2() { GC.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|g| g.json.clone()).unwrap_or_default() }
        else { wheel_state().json.clone() };
    env.new_string(json).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

extern "system" fn native_icon(env: JNIEnv, _: JClass, key: jint) -> jintArray {
    let pixels = if is_rac2() { GC.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|g| g.icons.get(&key).cloned()) }
        else { wheel_state().icons.get(&key).cloned() };
    match pixels { Some(p) => int_array(&env, &p), None => std::ptr::null_mut() }
}

/// Called once on the companion's own art thread (WeaponWheel's constructor), which can wait for the disc.
extern "system" fn native_planet_icon(env: JNIEnv, _: JClass, _root: JString) -> jintArray {
    let started = Instant::now();
    while PLANET.get().is_none() && started.elapsed().as_secs() < 60 {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    match PLANET.get().and_then(|p| p.as_ref()) { Some(p) => int_array(&env, p), None => std::ptr::null_mut() }
}

extern "system" fn native_select(_: JNIEnv, _: JClass, slot: jint, item: jint, generation: jlong) {
    if slot >= 0 && item > 0 {
        *PENDING_SLOT.lock().unwrap_or_else(|e| e.into_inner()) = Some((slot as usize, item, generation as u64));
    }
}

extern "system" fn native_menu_mode(_: JNIEnv, _: JClass) -> jboolean { MENU_VISIBLE.load(Ordering::Acquire) as jboolean }

extern "system" fn native_menu_button(_: JNIEnv, _: JClass, button: jint) {
    if !SECONDARY.load(Ordering::Acquire) { return; }
    // Outside menus only their open buttons are allowed. A late footer tap cannot jump, attack or aim.
    let allowed = if MENU_VISIBLE.load(Ordering::Acquire) { 0xf000 | 0x800 | 0x100 | 0x40 | 0x20 | 0x10 | 4 | 8 } else { 0x800 };
    *MENU_BUTTON.lock().unwrap_or_else(|e| e.into_inner()) = Some((button as u32 & allowed, Instant::now()));
}

// The pause map's drag and pinch (ReRAC's `touch_map`) move the game's own map view: not done yet.
/// The pause Quick Select page: put `item` in ring slot `slot` (applied on the game's thread, menu up only).
extern "system" fn native_quick_select_assign(_: JNIEnv, _: JClass, slot: jint, item: jint) {
    if !MENU_VISIBLE.load(Ordering::Acquire) || !(0..8).contains(&slot) { return; }
    *QS_ASSIGN.lock().unwrap_or_else(|e| e.into_inner()) = Some((slot as usize, item));
}

extern "system" fn native_menu_touch(_: JNIEnv, _: JClass, page: jlong, x: f32, y: f32) {
    if !MENU_VISIBLE.load(Ordering::Acquire) || !x.is_finite() || !y.is_finite() { return; }
    *MENU_TOUCH.lock().unwrap_or_else(|e| e.into_inner()) = Some((page as u32, x, y));
}
extern "system" fn native_menu_gesture(_: JNIEnv, _: JClass, _x: f32, _y: f32, _dx: f32, _dy: f32, _scale: f32) {}

extern "system" fn native_map_view(_: JNIEnv, _: JClass, zoom: f32, u: f32, v: f32, follow: jboolean) {
    if ![zoom, u, v].iter().all(|v| v.is_finite()) { return; }
    *MAP_VIEW.lock().unwrap_or_else(|e| e.into_inner()) = Some(wheel::MapView {
        zoom: zoom.clamp(0.65, 4.0), centre: (follow == 0).then_some([u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)]),
    });
}

extern "system" fn native_map_visible(_: JNIEnv, _: JClass, visible: jboolean) { MAP_VISIBLE.store(visible != 0, Ordering::Relaxed); }

extern "system" fn native_companion(env: JNIEnv, _: JClass) -> jstring {
    if is_rac2() {
        let json = GC.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|g| g.companion.clone()).unwrap_or_default();
        let json = if json.is_empty() { "{}".to_string() } else { json };
        return env.new_string(json).map_or(std::ptr::null_mut(), |s| s.into_raw());
    }
    let state = wheel_state();
    let mut data = state.companion.clone();
    data["generation"] = state.generation.into();
    data["textures"] = state.picture_revision.into();
    drop(state); // Java allocation/serialization cannot hold up the game thread.
    env.new_string(data.to_string()).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

extern "system" fn native_secondary(_: JNIEnv, _: JClass, active: jboolean) {
    SECONDARY.store(active != 0, Ordering::Release);
    if active == 0 {
        MENU_VISIBLE.store(false, Ordering::Release);
        clear_companion_input();
    }
}
