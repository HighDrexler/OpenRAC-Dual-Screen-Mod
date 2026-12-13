package dev.openrac.mods.dualscreen;

// Ported unchanged from ReRAC (android/app/src/main/java/org/rerac/android/SkillPointList.java), but for its native calls, which go to Bridge.

/** Local companion navigation only: has no controller, menu-mode or save-writing API. */
final class SkillPointList {
    private int level = Integer.MIN_VALUE;
    private int[] ids = new int[0];
    int selected = -1;
    float scroll;
    void update(int nextLevel, int[] nextIds, boolean[] complete) {
        boolean changed = nextLevel != level;
        level = nextLevel; ids = nextIds.clone();
        if (changed || selected != -1 && !contains(selected)) {
            scroll = 0; selected = ids.length == 0 ? -1 : ids[0];
            for (int i = 0; i < ids.length; i++) if (i >= complete.length || !complete[i]) { selected = ids[i]; break; }
        }
    }
    boolean contains(int id) { for (int candidate : ids) if (candidate == id) return true; return false; }
    void toggle(int id) { if (contains(id)) selected = selected == id ? -1 : id; }
    void drag(float offset, float maximum) { scroll = clamp(offset, maximum); }
    void bound(float maximum) { scroll = clamp(scroll, maximum); }
    private static float clamp(float value, float maximum) {
        if (!Float.isFinite(value) || !Float.isFinite(maximum)) return 0;
        return Math.max(0, Math.min(Math.max(0, maximum), value));
    }
}
