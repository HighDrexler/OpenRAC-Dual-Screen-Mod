package dev.openrac.mods.dualscreen;

/**
 * The companion's native calls: the ones ReRAC's GameActivity declares for its WeaponWheel, with
 * the same names and signatures. The mod's library registers them (companion/src/jni.rs).
 */
final class Bridge {
    private Bridge() {}

    static native String nativeWheel();
    static native int[] nativeIcon(int key);
    static native int[] nativePlanetIcon(String dataRoot);
    static native void nativeSelect(int slot, int item, long generation);
    static native boolean nativeMenuMode();
    static native void nativeMenuButton(int button);
    static native void nativeMenuTouch(long page, float x, float y);
    /** The pause Quick Select page (dual-screen mod): put an item in a ring slot. */
    static native void nativeQuickSelectAssign(int slot, int item);
    static native void nativeMenuGesture(float x, float y, float dx, float dy, float scale);
    static native String nativeCompanion();
    static native void nativeMapView(float zoom, float u, float v, boolean follow);
    static native void nativeMapVisible(boolean visible);
    static native void nativeSecondary(boolean active);
}
