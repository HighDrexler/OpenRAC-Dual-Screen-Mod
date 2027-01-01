// Dual screen companion for OpenRAC: ReRAC's companion screen, on a device's second display (the AYN
// Thor's lower screen).
//
// Three parts: ReRAC's Java companion (java/, loaded from memory into OpenRAC's process), ReRAC's own
// game code fed from OpenRAC's game memory (companion/, Rust), and this file, which joins them to the
// port. OpenRAC's mod interface has no call for a second display, so on Android the mod reaches the
// game's activity itself: SDL (libSDL3.so, which the port runs on) gives the JNI environment and the
// activity, the Java half is loaded with InMemoryDexClassLoader, and it opens an
// android.app.Presentation on the other screen. This is a prototype: it leans on how the port is built
// today (SDL3, an Activity), not on the SDK.
#include "openrac/mod.hpp"

#include <cstring>
#include <cstdint>
#include <string>

#ifdef __ANDROID__
#include <android/log.h>
#include <dlfcn.h>
#include <jni.h>

#include "companion_dex.h"

// companion/src/lib.rs
// The game's msg_string (OpenRAC's hook entry, since API 1.21): the text of a message id as the game shows it,
// the port's own rows (its Video entry) included. Called by the companion on the game's thread (on_frame).
using MsgString = std::int32_t (*)(std::int32_t);
static MsgString g_msg_string = nullptr;
extern "C" std::int32_t ds_msg_string(std::int32_t id) {
    return g_msg_string != nullptr ? g_msg_string(id) : 0;
}

extern "C" {
void ds_open_disc(const char* path);
void ds_frame(std::uint8_t* memory, openrac_gaddr (*relocate)(openrac_gaddr), int phase, int level);
std::uint32_t ds_pad_buttons();
int ds_register(JNIEnv* env, jclass bridge);
}
#endif

namespace {

#ifdef __ANDROID__

constexpr const char* kTag = "openrac-dual-screen";

// Presses the companion's buttons into pad 0's report. libpad's report: byte 0 the status, byte 1
// the mode, bytes 2 and 3 the buttons with 0 for pressed (2: Select L3 R3 Start Up Right Down
// Left; 3: L2 R2 L1 R1 Triangle Circle Cross Square), then the sticks.
void press(int port, std::uint8_t* report, int size) {
    // OpenRAC's report starts at the buttons (bytes 0-1, active low), then the sticks: no libpad header.
    if (port != 0 || size < 2) {
        return;
    }
    const std::uint32_t mask = ds_pad_buttons();
    if (mask == 0) {
        return;
    }
    report[0] = static_cast<std::uint8_t>(report[0] & ~(mask >> 8));
    report[1] = static_cast<std::uint8_t>(report[1] & ~(mask & 0xff));
}

// Logs and clears a pending Java exception; true when there was one.
bool failed(JNIEnv* env, const char* step) {
    if (!env->ExceptionCheck()) {
        return false;
    }
    env->ExceptionDescribe();
    env->ExceptionClear();
    __android_log_print(ANDROID_LOG_WARN, kTag, "%s failed", step);
    return true;
}

// Loads the Java half into the game's process, registers ReRAC's natives on it and starts it.
// Returns an empty string, or why not.
std::string start_companion(const std::string& game) {
    void* sdl = dlopen("libSDL3.so", RTLD_NOW | RTLD_NOLOAD);
    if (sdl == nullptr) {
        return "the port does not run on SDL3 here";
    }
    auto get_env = reinterpret_cast<void* (*)()>(dlsym(sdl, "SDL_GetAndroidJNIEnv"));
    auto get_activity = reinterpret_cast<void* (*)()>(dlsym(sdl, "SDL_GetAndroidActivity"));
    if (get_env == nullptr || get_activity == nullptr) {
        return "SDL has no Android JNI calls";
    }
    auto* env = static_cast<JNIEnv*>(get_env());
    auto activity = static_cast<jobject>(get_activity());
    if (env == nullptr || activity == nullptr) {
        return "no Android activity";
    }
    if (env->PushLocalFrame(16) != 0) {
        return "out of JNI references";
    }

    std::string why;
    do {
        // The activity's class loader, so the companion sees the framework as the game does.
        jclass activity_class = env->GetObjectClass(activity);
        jmethodID get_loader = env->GetMethodID(activity_class, "getClassLoader", "()Ljava/lang/ClassLoader;");
        jobject parent = env->CallObjectMethod(activity, get_loader);
        if (failed(env, "getClassLoader")) { why = "no class loader"; break; }

        jobject dex = env->NewDirectByteBuffer(const_cast<unsigned char*>(kCompanionDex),
                                               static_cast<jlong>(sizeof kCompanionDex));
        jclass loader_class = env->FindClass("dalvik/system/InMemoryDexClassLoader");
        if (failed(env, "InMemoryDexClassLoader") || dex == nullptr) { why = "cannot load code from memory"; break; }
        jmethodID make_loader = env->GetMethodID(loader_class, "<init>",
                                                 "(Ljava/nio/ByteBuffer;Ljava/lang/ClassLoader;)V");
        jobject loader = env->NewObject(loader_class, make_loader, dex, parent);
        if (failed(env, "new InMemoryDexClassLoader")) { why = "the companion's code did not load"; break; }

        jmethodID load_class = env->GetMethodID(loader_class, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;");
        auto bridge = static_cast<jclass>(
            env->CallObjectMethod(loader, load_class, env->NewStringUTF("dev.openrac.mods.dualscreen.Bridge")));
        if (failed(env, "loadClass Bridge") || bridge == nullptr) { why = "no Bridge class"; break; }
        if (ds_register(env, bridge) != 0 || failed(env, "RegisterNatives")) {
            why = "could not register the companion's native calls";
            break;
        }
        auto companion = static_cast<jclass>(
            env->CallObjectMethod(loader, load_class, env->NewStringUTF("dev.openrac.mods.dualscreen.Companion")));
        if (failed(env, "loadClass Companion") || companion == nullptr) { why = "no Companion class"; break; }

        // The classes and their loader live as long as the process.
        env->NewGlobalRef(loader);
        env->NewGlobalRef(bridge);
        env->NewGlobalRef(companion);

        jmethodID start = env->GetStaticMethodID(companion, "start", "(Landroid/app/Activity;Ljava/lang/String;)V");
        env->CallStaticVoidMethod(companion, start, activity, env->NewStringUTF(game.c_str()));
        if (failed(env, "Companion.start")) { why = "the companion did not start"; break; }
    } while (false);

    env->PopLocalFrame(nullptr);
    return why;
}

#endif  // __ANDROID__

#ifdef __ANDROID__
// OpenRAC's folder of the game's disc: the files its set-up wrote and their sector map, or in an older set-up
// disc.iso (companion/src/image.rs). A port that cannot name the game's data folder keeps it where the Android
// launcher installs games. Empty when neither is known.
static std::string disc_folder(openrac::Mod& mod, const std::string& game) {
    std::string data;
    if (mod.game_data_dir(game.c_str(), data) <= 0) {
        void* sdl = dlopen("libSDL3.so", RTLD_NOW | RTLD_NOLOAD);
        auto files = sdl ? reinterpret_cast<const char* (*)()>(dlsym(sdl, "SDL_GetAndroidInternalStoragePath")) : nullptr;
        const char* root = files ? files() : nullptr;
        if (root == nullptr) {
            return {};
        }
        data = std::string(root) + "/games/active/" + game + "/data";
    }
    return data + "/iso_data/" + game;
}
#endif

// Going Commando: OpenRAC's hook entries the companion calls on the game's thread (crate gc.rs).
using Rac2Fn = std::int32_t (*)(std::int32_t);
static Rac2Fn g_rac2_equip = nullptr;
static Rac2Fn g_rac2_text = nullptr;
extern "C" std::int32_t ds_rac2_equip(std::int32_t item) { return g_rac2_equip != nullptr ? g_rac2_equip(item) : 0; }
extern "C" std::int32_t ds_rac2_text(std::int32_t id) { return g_rac2_text != nullptr ? g_rac2_text(id) : 0; }
extern "C" void ds_frame_rac2(std::uint8_t* memory, openrac_gaddr (*relocate)(openrac_gaddr), int phase, int level);
extern "C" void ds_start_rac2(const char* iso);

// Going Commando (NTSC-U v2.00): its quick select on the companion (gc.rs).
static void load_rac2(openrac::Mod& mod) {
#ifndef __ANDROID__
    mod.info("no second screen on this platform; the companion is Android only");
#else
    if (!mod.setting<bool>("enabled")) {
        mod.info("off in the mod's settings");
        return;
    }
    const openrac_api* api = &mod.api();
    g_rac2_equip = reinterpret_cast<Rac2Fn>(api->hook_entry("Item_Equip", "i32(i32)"));
    g_rac2_text = reinterpret_cast<Rac2Fn>(api->hook_entry("Text_ById", "i32(i32)"));
    if (g_rac2_equip == nullptr) mod.warn("no Item_Equip: the companion cannot equip");
    const std::string disc = disc_folder(mod, "rac2");
    ds_start_rac2(disc.empty() ? nullptr : disc.c_str());
    mod.on_pad([](int port, std::uint8_t* report, int size) { press(port, report, size); });
    mod.on_frame([&mod, api] {
        const openrac_play_status status = mod.play_status();
        ds_frame_rac2(mod.memory().base(), api->relocate_data, status.phase, status.level);
    });
    const std::string why = start_companion("rac2");
    if (!why.empty()) {
        mod.warn("no companion: " + why);
        return;
    }
    mod.info("companion started (Going Commando)");
#endif
}

// Up Your Arsenal: the game's own functions the companion calls on the game's thread (uya.rs), by the disc's names.
using Rac3Equip = std::int32_t (*)(std::int32_t);
using Rac3Transform = std::int32_t (*)(std::int32_t, openrac_gaddr, std::int32_t);
using Rac3Icons = void (*)(std::int32_t, std::int32_t);
static const openrac_api* g_rac3_api = nullptr;
static Rac3Equip g_rac3_equip = nullptr;
static Rac3Transform g_rac3_transform = nullptr;
static Rac3Icons g_rac3_icons = nullptr;

// hero_item_request: asks for an item in the hand (or the boots', suit's or back's slot).
extern "C" std::int32_t ds_rac3_equip(std::int32_t item) { return g_rac3_equip != nullptr ? g_rac3_equip(item) : 0; }

// map_transform_get: the world to map transform of `level` where the hero is (-1: the area he is in), into `out`.
extern "C" std::int32_t ds_rac3_map_transform(std::int32_t level, float* out) {
    if (g_rac3_transform == nullptr) {
        return 0;
    }
    openrac_gaddr stack = 0;
    const openrac_gaddr room = g_rac3_api->stack_push(4 * sizeof(float), &stack);
    const std::int32_t done = g_rac3_transform(level, room, -1);
    std::memcpy(out, g_rac3_api->memory + room, 4 * sizeof(float));
    g_rac3_api->stack_pop(stack);
    return done;
}

// map_icons_setup: places the map's icons, without moving the map's view.
extern "C" std::int32_t ds_rac3_map_icons(std::int32_t level) {
    if (g_rac3_icons == nullptr) {
        return 0;
    }
    g_rac3_icons(level, 0);
    return 1;
}

extern "C" void ds_start_rac3(int pal, const char* disc);
extern "C" void ds_frame_rac3(std::uint8_t* memory, openrac_gaddr (*relocate)(openrac_gaddr),
                              openrac_gaddr (*relocate_level)(int, openrac_gaddr), int phase, int level);

// Up Your Arsenal (NTSC-U and PAL), its single-player levels.
static void load_rac3(openrac::Mod& mod) {
#ifndef __ANDROID__
    mod.info("no second screen on this platform; the companion is Android only");
#else
    if (!mod.setting<bool>("enabled")) {
        mod.info("off in the mod's settings");
        return;
    }
    const openrac_api* api = &mod.api();
    const bool pal = mod.version() == "pal";
    g_rac3_api = api;
    g_rac3_equip = reinterpret_cast<Rac3Equip>(api->function(pal ? "func_L01_0044CD60" : "func_L01_00449AE8"));
    g_rac3_transform = reinterpret_cast<Rac3Transform>(api->function(pal ? "func_L01_00431608" : "func_L01_0042E778"));
    g_rac3_icons = reinterpret_cast<Rac3Icons>(api->function(pal ? "func_L01_00438028" : "func_L01_00434F68"));
    if (g_rac3_equip == nullptr) mod.warn("no hero_item_request: the companion cannot equip");
    if (g_rac3_transform == nullptr) mod.warn("no map_transform_get: the companion has no map");
    if (g_rac3_icons == nullptr) mod.warn("no map_icons_setup: the companion's map has no markers");
    const std::string disc = disc_folder(mod, "rac3");
    ds_start_rac3(pal ? 1 : 0, disc.empty() ? nullptr : disc.c_str());
    mod.on_pad([](int port, std::uint8_t* report, int size) { press(port, report, size); });
    mod.on_frame([&mod, api] {
        const openrac_play_status status = mod.play_status();
        ds_frame_rac3(mod.memory().base(), api->relocate_data, api->relocate_level_data, status.phase, status.level);
    });
    const std::string why = start_companion("rac3");
    if (!why.empty()) {
        mod.warn("no companion: " + why);
        return;
    }
    mod.info("companion started (Up Your Arsenal)");
#endif
}

// Deadlocked's ui_player_try_equip_weapon: equips an item for a player when the game allows it.
using Rac4Equip = std::int32_t (*)(std::int32_t, std::int32_t);
static Rac4Equip g_rac4_equip = nullptr;
extern "C" std::int32_t ds_rac4_equip(std::int32_t item) { return g_rac4_equip != nullptr ? g_rac4_equip(0, item) : 0; }

extern "C" void ds_start_rac4(int pal, const char* disc);
extern "C" void ds_frame_rac4(std::uint8_t* memory, openrac_gaddr (*relocate)(openrac_gaddr), int phase, int level,
                              const float* own);

// Deadlocked, its campaign (dl.rs). The manifest names NTSC-U only: OpenRAC 1.3 does not offer the PAL disc yet.
static void load_rac4(openrac::Mod& mod) {
#ifndef __ANDROID__
    mod.info("no second screen on this platform; the companion is Android only");
#else
    if (!mod.setting<bool>("enabled")) {
        mod.info("off in the mod's settings");
        return;
    }
    const openrac_api* api = &mod.api();
    const bool pal = mod.version() == "pal";
    g_rac4_equip = reinterpret_cast<Rac4Equip>(api->function(pal ? "func_00498F30" : "func_004981F8"));
    if (g_rac4_equip == nullptr) mod.warn("no ui_player_try_equip_weapon: the companion cannot equip");
    const std::string disc = disc_folder(mod, "rac4");
    ds_start_rac4(pal ? 1 : 0, disc.empty() ? nullptr : disc.c_str());
    mod.on_pad([](int port, std::uint8_t* report, int size) { press(port, report, size); });
    mod.on_frame([&mod, api] {
        const openrac_play_status status = mod.play_status();
        openrac_pose pose{};
        pose.size = sizeof pose;
        const bool placed = api->hero_pose(&pose) == OPENRAC_HOOK_OK;
        ds_frame_rac4(mod.memory().base(), api->relocate_data, status.phase, status.level, placed ? pose.position : nullptr);
    });
    const std::string why = start_companion("rac4");
    if (!why.empty()) {
        mod.warn("no companion: " + why);
        return;
    }
    mod.info("companion started (Deadlocked)");
#endif
}

void load(openrac::Mod& mod) {
    if (mod.game() == "rac4" && (mod.version() == "ntsc" || mod.version() == "pal")) {
        load_rac4(mod);
        return;
    }
    if (mod.game() == "rac3" && (mod.version() == "ntsc" || mod.version() == "pal")) {
        load_rac3(mod);
        return;
    }
    if (mod.game() == "rac2" && mod.version() == "ntsc2") {
        load_rac2(mod);
        return;
    }
    if (mod.game() != "rac1" || mod.version() != "ntsc") {
        // ReRAC's code names the game's memory by NTSC-U addresses, and reads the NTSC-U disc.
        throw openrac::Error("the dual screen companion is for Ratchet & Clank, Going Commando (NTSC-U), Up Your Arsenal and Deadlocked");
    }
#ifndef __ANDROID__
    mod.info("no second screen on this platform; the companion is Android only");
    return;
#else
    if (!mod.setting<bool>("enabled")) {
        mod.info("off in the mod's settings");
        return;
    }

    const std::string disc = disc_folder(mod, "rac1");
    if (disc.empty()) {
        throw openrac::Error("cannot find the game's data folder");
    }
    ds_open_disc(disc.c_str());

    mod.on_pad([](int port, std::uint8_t* report, int size) { press(port, report, size); });

    const openrac_api* api = &mod.api();
    g_msg_string = reinterpret_cast<MsgString>(api->hook_entry("msg_string", "i32(i32)"));
    mod.on_frame([&mod, api] {
        const openrac_play_status status = mod.play_status();
        ds_frame(mod.memory().base(), api->relocate_data, status.phase, status.level);
    });

    const std::string why = start_companion(std::string(mod.game()));
    if (!why.empty()) {
        mod.warn("no companion: " + why);
        return;
    }
    mod.info("companion started");
#endif
}

}  // namespace

OPENRAC_MOD_CPP("dual-screen", "0.3.0", load)
