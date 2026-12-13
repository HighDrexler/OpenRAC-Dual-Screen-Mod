package dev.openrac.mods.dualscreen;

// Ported unchanged from ReRAC (android/app/src/main/java/org/rerac/android/MapTransform.java), but for its native calls, which go to Bridge.

/** Reprojects a cached native 512x384 map without waiting for another game snapshot. */
final class MapTransform {
    float scale=1, x, y;

    void set(float sampledU,float sampledV,float sampledZoom,
             float centreU,float centreV,float zoom,boolean mirror) {
        scale=zoom/sampledZoom;
        x=256*(1-scale)+(sampledU-centreU)*512*zoom*(mirror?-1:1);
        y=192*(1-scale)+(sampledV-centreV)*512*zoom;
    }

    static float pan(float start,float pixels,float zoom,float displayScale,boolean mirror) {
        return Math.max(0,Math.min(1,start-pixels/(512*zoom*displayScale)*(mirror?-1:1)));
    }
}
