package dev.openrac.mods.dualscreen;

// Ported unchanged from ReRAC (android/app/src/main/java/org/rerac/android/WeaponWheel.java), but for its native calls, which go to Bridge.

import android.content.Context;
import android.graphics.*;
import android.os.*;
import android.view.*;
import org.json.*;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;

/** Independent companion canvas: original game assets and live state, no main-screen capture. */
final class WeaponWheel extends View {
    private final Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final Handler handler = new Handler(Looper.getMainLooper());
    private final HashMap<Integer, Bitmap> textures = new HashMap<>();
    private JSONArray slots=new JSONArray(), draws=new JSONArray(), glyphs=new JSONArray();
    private JSONArray[] pageSlots={new JSONArray(),new JSONArray()},pageDraws={new JSONArray(),new JSONArray()};
    private int wheelPage;
    private boolean attached;
    private JSONObject collectibleInfo = new JSONObject();
    private String lastCollectibles = "";
    private final SkillPointList skillList = new SkillPointList();
    private final ArrayList<SkillRow> skillRows = new ArrayList<>();
    private final RectF skillButton = new RectF(), skillViewport = new RectF(), skillBack = new RectF();
    private boolean showingSkills, skillDragging, skillMoved;
    private float skillDownY, skillDownX, skillStartScroll, skillMaxScroll;
    private static final class SkillRow {
        final int id; final String name, instruction; final boolean complete;
        final RectF bounds = new RectF();
        ArrayList<String> lines;
        float textScale, textWidth;
        SkillRow(JSONObject data) { id=data.optInt("id",-1); name=data.optString("name");
            instruction=data.optString("instruction"); complete=data.optBoolean("complete"); }
    }
    private static volatile Bitmap planetBitmap;
    private final RectF pagerBox=new RectF();
    private final Path pagerPath=new Path();
    private JSONArray objectives=new JSONArray();
    private JSONArray map=new JSONArray(), menuPrims=new JSONArray(), menuPanels=new JSONArray();
    private long generation=-1, textureRevision=-1, page;
    private boolean enabled, menu, transitioning, focusedPanels;
    // Going Commando (dual-screen mod): the wheel says "gc"; the ring and the text are drawn here, in its look.
    private boolean gc;
    private int gcHeld;
    /** Going Commando's Megacorp logo (its HUD picture 0x755D), kept across levels once read. */
    private Bitmap gcLogo;
    private String lastError="";
    /** Going Commando's map: its picture's texture key, the hero on it (0..1) and his facing. */
    private JSONArray gcMarks=new JSONArray();
    private int gcMapKey; private float gcHeroU=.5f,gcHeroV=.5f,gcDirX,gcDirY=-1;
    private final Paint gcText=new Paint(Paint.ANTI_ALIAS_FLAG);
    private static final int GC_CYAN=Color.rgb(84,214,255), GC_ORANGE=Color.rgb(255,166,38), GC_STEEL=Color.rgb(22,34,48), GC_DEEP=Color.rgb(6,12,20);
    private static final int HOME=0,QUICK_SELECT=1,MAP=2;
    private int companionPage=HOME;
    private int mode, heldArrow;
    private boolean repeatingArrow, continuousArrows;
    private float originX=20, originY=108, boxW=210, boxH=200;
    private final RectF wheelBox=new RectF(), mapBox=new RectF();
    private final RectF bodyArea=new RectF(), mapArea=new RectF(), ringArea=new RectF(), objectiveArea=new RectF();
    private final Path panelPath=new Path();
    private final RectF homeBox=new RectF();
    private final ArrayList<Panel> panels=new ArrayList<>();
    private float downX,downY;
    private String lastWheel="",lastCompanion="",mapTitle="PLANET MAP";
    private float mapZoom=1.6f, centreU=.5f,centreV=.5f,panU,panV,mapScale=1;
    private float sampledU=.5f,sampledV=.5f,sampledZoom=1.6f,heroU=.5f,heroV=.5f;
    private final MapTransform mapTransform=new MapTransform();
    private boolean follow=true, mapMirror, draggingMap, pinchedMap;
    private final RectF mapControls=new RectF();
    private final ArrayList<DrawCommand> mapCommands=new ArrayList<>(),menuCommands=new ArrayList<>();
    private final HashMap<Integer,ColorMatrixColorFilter> tints=new HashMap<>();
    private final Rect glyphSource=new Rect();
    private final RectF glyphTarget=new RectF();
    private final ScaleGestureDetector pinch;
    private boolean panelsDirty=true;
    private ColorMatrixColorFilter tint(int r,int g,int b) {
        int key=(r<<16)|(g<<8)|b;
        ColorMatrixColorFilter filter=tints.get(key);
        if(filter==null) {
            if(tints.size()>256) tints.clear();
            filter=new ColorMatrixColorFilter(new float[]{r/128f,0,0,0,0, 0,g/128f,0,0,0, 0,0,b/128f,0,0, 0,0,0,1,0});
            tints.put(key,filter);
        }
        return filter;
    }
    /** Compile game primitives once per snapshot, never once per display refresh. */
    private final class DrawCommand {
        final Paint ink=new Paint(Paint.FILTER_BITMAP_FLAG);
        final Path path=new Path();
        final Matrix matrix=new Matrix();
        final Rect clip=new Rect();
        Bitmap bitmap;
        boolean valid,repeat;
        final int key;
        DrawCommand(JSONArray d) {
            key=d.optInt(0);
            JSONArray pos=d.optJSONArray(1),uv=d.optJSONArray(2),sc=d.optJSONArray(4);
            if(pos==null || uv==null || sc==null) return;
            float[] dst=new float[8],src=new float[8];
            float divisor=d.optBoolean(6)?16:1;
            for(int i=0;i<4;i++) {
                JSONArray a=pos.optJSONArray(i),b=uv.optJSONArray(i); if(a==null || b==null) return;
                dst[i*2]=(float)a.optDouble(0); dst[i*2+1]=(float)a.optDouble(1);
                src[i*2]=(float)b.optDouble(0)/divisor; src[i*2+1]=(float)b.optDouble(1)/divisor;
            }
            clip.set(sc.optInt(0),sc.optInt(2),sc.optInt(1)+1,sc.optInt(3)+1);
            path.moveTo(dst[0],dst[1]); path.lineTo(dst[2],dst[3]);
            path.lineTo(dst[6],dst[7]); path.lineTo(dst[4],dst[5]); path.close();
            int rgba=(int)d.optLong(3),alpha=Math.min(255,(rgba>>>24)*255/128);
            if(key==0) ink.setColor(Color.argb(alpha,rgba&255,(rgba>>>8)&255,(rgba>>>16)&255));
            else {
                bitmap=texture(key); if(bitmap==null || !matrix.setPolyToPoly(src,0,dst,0,3)) return;
                ink.setColorFilter(tint(rgba&255,(rgba>>>8)&255,(rgba>>>16)&255)); ink.setAlpha(alpha);
                repeat=d.optBoolean(5);
                if(repeat) {
                    BitmapShader shader=new BitmapShader(bitmap,Shader.TileMode.REPEAT,Shader.TileMode.REPEAT);
                    shader.setLocalMatrix(matrix); ink.setShader(shader);
                }
            }
            valid=true;
        }
        boolean belongs(RectF r) {
            return clip.left>=r.left-1 && clip.top>=r.top-1 && clip.right<=r.right+1 && clip.bottom<=r.bottom+1;
        }
        void draw(Canvas c) { draw(c,true); }
        void draw(Canvas c,boolean sourceClip) {
            if(!valid) return;
            c.save(); if(sourceClip) c.clipRect(clip);
            // During a drag the map's own viewport moves. The outer display clip owns its bounds;
            // a repeating grid fills that clip instead of exposing the old viewport's edge.
            if(!sourceClip && repeat) c.drawPaint(ink);
            else if(bitmap==null || repeat) c.drawPath(path,ink);
            else {
                // Bounded bitmap sampling avoids CLAMP stretching an atlas edge across menu panels.
                c.clipPath(path); c.drawBitmap(bitmap,matrix,ink);
            }
            c.restore();
        }
    }
    private void compile(JSONArray source,ArrayList<DrawCommand> target) {
        target.clear();
        for(int i=0;i<source.length();i++) { JSONArray d=source.optJSONArray(i); if(d!=null) target.add(new DrawCommand(d)); }
    }
    private static final int BLUE=Color.rgb(136,168,255), GOLD=Color.rgb(255,255,32);
    private static final String[] NAV={"<","^","v",">","L1","R1","Back","Select","Cancel","Resume"};
    private static final String[] GC_NAV={"Left","Up","Down","Right"};
    private static final String[] GAME_NAV={"Quick Select","Map","Pause"};
    private static final int[] KEYS={0x8000,0x1000,0x4000,0x2000,4,8,0x10,0x40,0x20,0x800};
    private static final class Panel {
        final RectF source, target;
        final float scale;
        final ArrayList<DrawCommand> commands=new ArrayList<>();
        final RectF cell;
        Panel(RectF s,RectF cell) {
            source=s; this.cell=cell;
            scale=Math.min((cell.width()-16)/s.width(),(cell.height()-16)/s.height());
            float w=s.width()*scale,h=s.height()*scale;
            target=new RectF(cell.centerX()-w/2,cell.centerY()-h/2,cell.centerX()+w/2,cell.centerY()+h/2);
        }
    }
    private Bitmap texture(int key) {
        if(key==0) return null;
        Bitmap b=textures.get(key); if(b!=null) return b;
        int[] d=Bridge.nativeIcon(key);
        if(d==null || d.length<2 || d[0]<=0 || d[1]<=0 || (long)d[0]*d[1]!=d.length-2) return null;
        b=Bitmap.createBitmap(d,2,d[0],d[0],d[1],Bitmap.Config.ARGB_8888);
        textures.put(key,b); return b;
    }
    private static JSONArray array(JSONObject o,String key) { JSONArray a=o.optJSONArray(key); return a==null?new JSONArray():a; }
    private final Runnable poll=new Runnable() {
        @Override public void run() {
            boolean changed=false;
            try {
                String wheel=Bridge.nativeWheel();
                if(!wheel.equals(lastWheel)) {
                    JSONObject w=new JSONObject(wheel); lastWheel=wheel; changed=true;
                    long next=w.optLong("generation",-1);
                    if(next!=generation) {
                        textures.clear(); generation=next; lastCompanion="";
                        menuCommands.clear(); mapCommands.clear(); panels.clear(); panelsDirty=true;
                        menuPrims=new JSONArray(); menuPanels=new JSONArray();
                        mapZoom=1.6f; follow=true; draggingMap=false;
                        showingSkills=false; skillDragging=false; collectibleInfo=new JSONObject();
                        lastCollectibles=""; skillRows.clear();
                        Bridge.nativeMapVisible(companionPage!=QUICK_SELECT);
                    }
                    JSONArray pages=array(w,"pages");
                    int count=Math.max(2,pages.length());
                    pageSlots=new JSONArray[count]; pageDraws=new JSONArray[count];
                    for(int i=0;i<count;i++) {
                        JSONObject p=pages.optJSONObject(i);
                        pageSlots[i]=p==null?new JSONArray():array(p,"slots");
                        pageDraws[i]=p==null?new JSONArray():array(p,"draws");
                        for(int j=0;j<pageDraws[i].length();j++) texture(pageDraws[i].getJSONArray(j).getInt(0));
                    }
                    selectWheelPage(); glyphs=array(w,"glyphs");
                    JSONArray box=w.optJSONArray("box");
                    if(box!=null) { originX=(float)box.optDouble(0); originY=(float)box.optDouble(1); boxW=(float)box.optDouble(2); boxH=(float)box.optDouble(3); }
                    enabled=w.optBoolean("enabled");
                    gc=w.optBoolean("gc"); gcHeld=w.optInt("held");
                    JSONObject gm=gc?w.optJSONObject("map"):null;
                    gcMapKey=gm==null?0:gm.optInt("key");
                    if(gm!=null) {
                        texture(gcMapKey); JSONArray h=gm.optJSONArray("hero"),dr=gm.optJSONArray("dir");
                        if(h!=null) { gcHeroU=(float)h.optDouble(0,.5); gcHeroV=(float)h.optDouble(1,.5); if(follow) { centreU=gcHeroU; centreV=gcHeroV; } heroU=gcHeroU; heroV=gcHeroV; }
                        if(dr!=null) { gcDirX=(float)dr.optDouble(0); gcDirY=(float)dr.optDouble(1); }
                        gcMarks=array(gm,"marks"); for(int i=0;i<gcMarks.length();i++) { JSONArray mk=gcMarks.optJSONArray(i); if(mk!=null) texture(mk.optInt(0)); }
                    }
                    int logo=w.optInt("logo"); if(gc && logo!=0 && gcLogo==null) { texture(logo); gcLogo=textures.get(logo); }
                    if(gc) for(int i=0;i<count;i++) for(int j=0;j<pageSlots[i].length();j++) { JSONObject sl=pageSlots[i].optJSONObject(j); if(sl!=null) texture(sl.optInt("key")); }
                    texture(-2);
                }
                String companion=Bridge.nativeCompanion();
                if(!companion.equals(lastCompanion)) {
                    JSONObject s=new JSONObject(companion); lastCompanion=companion; changed=true;
                    boolean wasMenu=menu;
                    menu=s.optBoolean("menu"); mode=s.optInt("mode"); transitioning=s.optBoolean("transition");
                    continuousArrows=s.optBoolean("continuousArrows");
                    JSONObject start=menu && mode==3?s.optJSONObject("start"):null;
                    if(start!=null) { texture(start.optInt("boltIcon")); texture(start.optInt("skillIcon")); }
                    startPage=start;
                    JSONObject qs=menu && mode==3?s.optJSONObject("quickSelect"):null;
                    if(qs!=null) {
                        JSONArray ws=array(qs,"weapons"); boolean held=false;
                        for(int i=0;i<ws.length();i++) { JSONObject wp=ws.optJSONObject(i); if(wp==null) continue; texture(wp.optInt("key")); if(wp.optInt("id")==qsPicked) held=true; }
                        if(!held) qsPicked=-1;
                    } else qsPicked=-1;
                    qsPage=qs;
                    JSONObject collectibles=s.optJSONObject("collectibles");
                    if(collectibles!=null && !collectibles.toString().equals(lastCollectibles)) {
                        collectibleInfo=collectibles; lastCollectibles=collectibles.toString();
                        skillRows.clear(); JSONArray rows=array(collectibles,"skills");
                        int[] ids=new int[rows.length()]; boolean[] complete=new boolean[rows.length()];
                        for(int i=0;i<rows.length();i++) {
                            SkillRow row=new SkillRow(rows.getJSONObject(i)); skillRows.add(row);
                            ids[i]=row.id; complete[i]=row.complete;
                        }
                        skillList.update(collectibles.optInt("level",-1),ids,complete);
                        texture(collectibles.optInt("boltIcon")); texture(collectibles.optInt("skillIcon"));
                        texture(collectibles.optInt("checkIcon"));
                    }
                    if(menu && showingSkills) { showingSkills=false; skillDragging=false;
                        Bridge.nativeMapVisible(companionPage!=QUICK_SELECT); }
                    map=array(s,"map"); mapTitle=s.optString("mapTitle","PLANET MAP"); objectives=array(s,"objectives");
                    JSONArray centre=s.optJSONArray("mapCentre");
                    if(centre!=null) {
                        sampledU=(float)centre.optDouble(0,.5); sampledV=(float)centre.optDouble(1,.5);
                        if(follow) { centreU=sampledU; centreV=sampledV; }
                    }
                    sampledZoom=(float)s.optDouble("mapZoom",1.6);
                    JSONArray hero=s.optJSONArray("mapHero");
                    if(hero!=null) { heroU=(float)hero.optDouble(0,.5); heroV=(float)hero.optDouble(1,.5); }
                    mapMirror=s.optBoolean("mapMirror");
                    if(menu && (!transitioning || !wasMenu)) {
                        focusedPanels=s.optBoolean("focusedPanels");
                        menuPrims=array(s,"prims"); menuPanels=array(s,"panels"); page=s.optLong("page");
                        compile(menuPrims,menuCommands); panelsDirty=true;
                    }
                    if(menu!=wasMenu) { draggingMap=false; panelsDirty=true; }
                    compile(map,mapCommands);
                    long rev=s.optLong("textures");
                    if(rev!=textureRevision) {
                        // Keep unchanged portraits and map images; discard only unreferenced dynamic images.
                        HashSet<Integer> used=new HashSet<>();
                        for(DrawCommand d:mapCommands) used.add(d.key);
                        if(menu) for(DrawCommand d:menuCommands) used.add(d.key);
                        textures.keySet().removeIf(k->k>=20000 && !used.contains(k)); textureRevision=rev;
                    }
                }
            } catch(JSONException | NullPointerException e) {
                enabled=false;
                if(!String.valueOf(e).equals(lastError)) { lastError=String.valueOf(e); android.util.Log.w("openrac-dual-screen","companion poll: "+e,e); }
            }
            if(changed) invalidate(); handler.postDelayed(this,menu?50:100);
        }
    };
    private final Runnable repeatArrow=new Runnable() {
        @Override public void run() {
            if(heldArrow==0 || !menu || !Bridge.nativeMenuMode()) { heldArrow=0; return; }
            repeatingArrow=true;
            if(continuousArrows && (heldArrow & 0xa000)!=0) {
                Bridge.nativeMenuButton(heldArrow); handler.postDelayed(this,75);
            } else {
                Bridge.nativeMenuButton(0); handler.postDelayed(pressArrow,35);
            }
        }
    };
    private final Runnable pressArrow=new Runnable() {
        @Override public void run() {
            if(heldArrow==0 || !menu || !Bridge.nativeMenuMode()) return;
            Bridge.nativeMenuButton(heldArrow); handler.postDelayed(repeatArrow,85);
        }
    };
    WeaponWheel(Context context) {
        super(context); setFocusable(false);
        if(planetBitmap==null) new Thread(()->{
            int[] pixels=Bridge.nativePlanetIcon(new java.io.File(context.getFilesDir(),"gamedata").getPath());
            if(pixels!=null && pixels.length>=2 && pixels[0]>0 && pixels[1]>0 && (long)pixels[0]*pixels[1]==pixels.length-2) {
                Bitmap bitmap=Bitmap.createBitmap(pixels,2,pixels[0],pixels[0],pixels[1],Bitmap.Config.ARGB_8888);
                planetBitmap=bitmap; handler.post(()->{ if(attached) invalidate(); });
            }
        },"ReRAC-companion-art").start();
        pinch=new ScaleGestureDetector(context,new ScaleGestureDetector.SimpleOnScaleGestureListener() {
            @Override public boolean onScaleBegin(ScaleGestureDetector detector) { pinchedMap=true; return draggingMap; }
            @Override public boolean onScale(ScaleGestureDetector detector) {
                mapZoom=clamp(mapZoom*detector.getScaleFactor(),.65f,4); sendMap(); return true;
            }
        });
        setContentDescription("Ratchet and Clank companion. The planet at top left opens Home. Double arrows switch weapon wheels; additional owned weapons and gadgets appear automatically. Map opens the live map. The gold bolt counter and star show progress on this planet. Tap the star for skill-point instructions. Pause opens menus.");
    }
    @Override protected void onAttachedToWindow() {
        super.onAttachedToWindow(); attached=true;
        Bridge.nativeMapVisible(companionPage!=QUICK_SELECT); Bridge.nativeMapView(mapZoom,centreU,centreV,follow); handler.post(poll);
    }
    @Override protected void onDetachedFromWindow() {
        attached=false; handler.removeCallbacksAndMessages(null); heldArrow=0; Bridge.nativeMenuButton(0);
        textures.clear(); mapCommands.clear(); menuCommands.clear(); panels.clear(); super.onDetachedFromWindow();
    }
    // The reworked start page (the menu's root; dual-screen mod): rows and a status column, from "start".
    private JSONObject startPage;
    // The reworked pause Quick Select page (dual-screen mod): the companion's ring and the owned weapons, from
    // "quickSelect". A weapon tapped is held (qsPicked) until a ring slot is tapped.
    private JSONObject qsPage;
    private int qsPicked=-1;
    private final RectF qsRingBox=new RectF();
    private final float[] qsBox=new float[4];
    private final ArrayList<RectF> qsCells=new ArrayList<>();
    private final ArrayList<RectF> startRows=new ArrayList<>();
    private final RectF startStatus=new RectF(), startObjective=new RectF();
    private float unit() { return Math.min(getWidth()/640f,getHeight()/480f); }
    private float footer() { return (menu && !startFooter() && qsPage==null?76:42)*unit(); }
    /** The start page's own footer (Resume); a GC sub-screen ("sub") keeps the menu buttons instead. */
    private boolean startFooter() { return startPage!=null && !startPage.optBoolean("sub"); }
    private void resetPaint() { paint.setShader(null); paint.setColorFilter(null); paint.setAlpha(255); paint.setStyle(Paint.Style.FILL); }
    private void modulate(int r,int g,int b,int a) {
        paint.setColorFilter(tint(r,g,b));
        paint.setAlpha(Math.min(255,Math.max(0,a*255/128)));
    }
    private void quad(Canvas c,JSONArray d) {
        Bitmap b=textures.get(d.optInt(0)); if(b==null) return;
        float x=(float)d.optDouble(1),y=(float)d.optDouble(2),w=(float)d.optDouble(3),h=(float)d.optDouble(4);
        if(w==0 || h==0) return;
        resetPaint(); modulate(d.optInt(9),d.optInt(10),d.optInt(11),d.optInt(12));
        int u=d.optInt(5),v=d.optInt(6),tw=d.optInt(7),th=d.optInt(8);
        c.save(); c.translate(x,y); c.scale(w<0?-1:1,h<0?-1:1);
        glyphSource.set(u,v,u+tw,v+th); glyphTarget.set(0,0,Math.abs(w),Math.abs(h));
        c.drawBitmap(b,glyphSource,glyphTarget,paint); c.restore();
    }
    private float textWidth(String text,float scale) {
        if(gc && glyphs.length()==0) { gcText.setTypeface(Typeface.create("sans-serif-condensed",Typeface.BOLD)); gcText.setTextSize(15*scale); return gcText.measureText(text); }
        float width=0;
        for(int i=0;i<text.length();i++) { JSONArray g=glyphs.optJSONArray(text.charAt(i)); if(g!=null) width+=g.optInt(3)*scale; }
        return width;
    }
    private void fittedLabel(Canvas c,String text,float cx,float y,float scale,float maxWidth,int color) {
        float width=textWidth(text,scale);
        label(c,text,cx,y,width>maxWidth?scale*maxWidth/width:scale,color);
    }
    private void objective(Canvas c,String text,RectF area) {
        float u=unit(),scale=.82f*u,y=area.top;
        String line="";
        for(String word:text.split("\\s+")) {
            String next=line.isEmpty()?word:line+" "+word;
            if(textWidth(next,scale)>area.width() && !line.isEmpty()) {
                label(c,line,area.centerX(),y,scale,BLUE); y+=15*u; line=word;
                if(y+14*u>area.bottom) return;
            } else line=next;
        }
        if(!line.isEmpty() && y+14*u<=area.bottom) fittedLabel(c,line,area.centerX(),y,scale,area.width(),BLUE);
    }
    private void label(Canvas c,String text,float cx,float y,float scale,int color) {
        if(gc && glyphs.length()==0) {
            gcText.setTypeface(Typeface.create("sans-serif-condensed",Typeface.BOLD)); gcText.setTextSize(15*scale);
            gcText.setTextAlign(Paint.Align.CENTER); gcText.setColor(color==GOLD?GC_ORANGE:color==BLUE?GC_CYAN:color);
            gcText.setShadowLayer(3*scale,0,0,Color.argb(160,0,0,0));
            c.drawText(text,cx,y+13*scale,gcText); return;
        }
        Bitmap font=textures.get(-2); if(font==null && gc) font=texture(-2); if(font==null) return;
        if(gc) color=color==GOLD?GC_ORANGE:color==BLUE?GC_CYAN:color;
        float width=0;
        for(int i=0;i<text.length();i++) { JSONArray g=glyphs.optJSONArray(text.charAt(i)); if(g!=null) width+=g.optInt(3); }
        float x=cx-width*scale/2;
        resetPaint(); modulate(Color.red(color),Color.green(color),Color.blue(color),128);
        for(int i=0;i<text.length();i++) {
            char ch=text.charAt(i); JSONArray g=glyphs.optJSONArray(ch); if(g==null || g.optInt(3)==0) continue;
            int u=g.optInt(0),v=g.optInt(1); float gy=y+g.optInt(2)*scale;
            if(ch!=' ') { glyphSource.set(u,v,u+16,v+16); glyphTarget.set(x,gy,x+16*scale,gy+16*scale); c.drawBitmap(font,glyphSource,glyphTarget,paint); }
            x+=g.optInt(3)*scale;
        }
        resetPaint();
    }
    private void panel(Canvas c,RectF r,boolean bright) {
        resetPaint(); float u=unit(),a=8*u;
        Path p=panelPath; p.reset(); p.moveTo(r.left+a,r.top); p.lineTo(r.right-a,r.top); p.lineTo(r.right,r.top+a);
        p.lineTo(r.right,r.bottom-a); p.lineTo(r.right-a,r.bottom); p.lineTo(r.left+a,r.bottom);
        p.lineTo(r.left,r.bottom-a); p.lineTo(r.left,r.top+a); p.close();
        paint.setColor(Color.rgb(12,15,25)); c.drawPath(p,paint);
        paint.setStyle(Paint.Style.STROKE); paint.setStrokeWidth(2*u); paint.setColor(bright?BLUE:Color.rgb(109,112,83)); c.drawPath(p,paint);
        paint.setStrokeWidth(u); paint.setColor(Color.rgb(41,48,64));
        c.drawLine(r.left+12*u,r.bottom-5*u,r.right-12*u,r.bottom-5*u,paint); resetPaint();
    }
    private void liveMap(Canvas c,RectF area) {
        panel(c,area,companionPage==MAP); float u=unit();
        fittedLabel(c,mapTitle.isEmpty()?"PLANET MAP":mapTitle,area.centerX(),area.top+8*u,u,area.width()-24*u,BLUE);
        float objectiveHeight=objectives.length()>0?(companionPage==MAP?48:35)*u:0;
        mapControls.set(area.left+8*u,area.bottom-32*u,area.right-8*u,area.bottom-3*u);
        mapBox.set(area.left+8*u,area.top+30*u,area.right-8*u,mapControls.top-objectiveHeight-5*u);
        Bitmap gcMap=gc?textures.get(gcMapKey):null;
        if(gc) {
            if(gcMap==null) label(c,"NO MAP AVAILABLE",area.centerX(),mapBox.centerY()-8*u,.8f*u,BLUE);
            else {
                // The planet's 512x512 map, the view centred on Ratchet (or where it was dragged), his arrow on top.
                float s=gcMapScale();
                float ox=mapBox.centerX()-centreU*512*s,oy=mapBox.centerY()-centreV*512*s;
                c.save(); c.clipRect(mapBox);
                c.drawColor(gcMap.getPixel(1,1)|0xff000000);
                resetPaint(); paint.setFilterBitmap(true);
                glyphTarget.set(ox,oy,ox+512*s,oy+512*s); c.drawBitmap(gcMap,null,glyphTarget,paint);
                for(int i=0;i<gcMarks.length();i++) {
                    JSONArray mk=gcMarks.optJSONArray(i); Bitmap b=mk==null?null:textures.get(mk.optInt(0)); if(b==null) continue;
                    float mx=ox+(float)mk.optDouble(1)*512*s,my=oy+(float)mk.optDouble(2)*512*s,half=(mk.optBoolean(3)?13:9)*u;
                    resetPaint(); paint.setFilterBitmap(true); glyphTarget.set(mx-half,my-half,mx+half,my+half); c.drawBitmap(b,null,glyphTarget,paint);
                }
                float hx=ox+gcHeroU*512*s,hy=oy+gcHeroV*512*s,r=11*u;
                Path p=panelPath; p.reset();
                float px=-gcDirY,py=gcDirX;
                p.moveTo(hx+gcDirX*r*1.3f,hy+gcDirY*r*1.3f); p.lineTo(hx-gcDirX*r*.8f+px*r*.85f,hy-gcDirY*r*.8f+py*r*.85f);
                p.lineTo(hx-gcDirX*r*.35f,hy-gcDirY*r*.35f); p.lineTo(hx-gcDirX*r*.8f-px*r*.85f,hy-gcDirY*r*.8f-py*r*.85f); p.close();
                resetPaint(); paint.setAntiAlias(true); paint.setColor(GC_ORANGE); c.drawPath(p,paint);
                paint.setStyle(Paint.Style.STROKE); paint.setStrokeWidth(2*u); paint.setColor(Color.BLACK); c.drawPath(p,paint);
                resetPaint(); c.restore();
            }
        }
        else if(mapCommands.isEmpty()) label(c,"NO MAP AVAILABLE",area.centerX(),mapBox.centerY()-8*u,.8f*u,BLUE);
        else {
            // Fill the panel, keeping the player at its centre and the game's projection undistorted.
            mapScale=Math.max(mapBox.width()/512,mapBox.height()/384);
            c.save(); c.clipRect(mapBox); c.translate(mapBox.centerX()-256*mapScale,mapBox.centerY()-192*mapScale); c.scale(mapScale,mapScale);
            // Reproject the cached map at touch/display speed. Native map/exploration cadence stays 10 Hz/2 Hz.
            // Each snapshot carries the camera used to draw it, so delayed updates cannot snap a drag backwards.
            mapTransform.set(sampledU,sampledV,sampledZoom,centreU,centreV,mapZoom,mapMirror);
            c.translate(mapTransform.x,mapTransform.y); c.scale(mapTransform.scale,mapTransform.scale);
            for(DrawCommand d:mapCommands) d.draw(c,false);
            c.restore();
        }
        if(objectiveHeight>0) {
            objectiveArea.set(area.left+10*u,mapBox.bottom+5*u,area.right-10*u,mapControls.top);
            objective(c,objectives.optString(0),objectiveArea);
        }
        label(c,"-",mapControls.left+mapControls.width()/6,mapControls.top+6*u,1.2f*u,BLUE);
        label(c,follow?"Tracking":"Follow",mapControls.centerX(),mapControls.top+7*u,.8f*u,follow?GOLD:BLUE);
        label(c,"+",mapControls.right-mapControls.width()/6,mapControls.top+6*u,1.2f*u,BLUE);
    }
    private void preparePanels(RectF area) {
        panels.clear(); ArrayList<RectF> sources=new ArrayList<>();
        for(int i=0;i<menuPanels.length();i++) {
            JSONArray r=menuPanels.optJSONArray(i); if(r==null) continue;
            RectF source=new RectF(r.optInt(0),r.optInt(1),r.optInt(0)+r.optInt(2),r.optInt(1)+r.optInt(3));
            boolean content=false;
            for(DrawCommand d:menuCommands) if(d.key!=0 && d.belongs(source)) { content=true; break; }
            if((focusedPanels || content) && !sources.contains(source)) sources.add(source);
        }
        boolean modal=false;
        for(DrawCommand d:menuCommands) if(d.key!=0 && d.clip.equals(new Rect(0,0,512,416))) { modal=true; break; }
        modal=modal && !focusedPanels;
        if(modal || sources.isEmpty()) { sources.clear(); sources.add(new RectF(0,0,512,416)); }
        int cols=sources.size()>1?2:1, rows=(sources.size()+cols-1)/cols;
        float gap=10*unit(),cw=(area.width()-gap*(cols-1))/cols,ch=(area.height()-gap*(rows-1))/rows;
        for(int i=0;i<sources.size();i++) {
            RectF cell=new RectF(area.left+(i%cols)*(cw+gap),area.top+(i/cols)*(ch+gap),0,0); cell.right=cell.left+cw; cell.bottom=cell.top+ch;
            Panel p=new Panel(sources.get(i),cell); panels.add(p);
            for(DrawCommand d:menuCommands) if(sources.size()==1 && modal || d.belongs(p.source)) p.commands.add(d);
        }
        panelsDirty=false;
    }
    private void menuCanvas(Canvas c,RectF area) {
        if(panelsDirty) preparePanels(area);
        boolean empty=focusedPanels && !panels.isEmpty();
        for(Panel p:panels) if(!p.commands.isEmpty()) { empty=false; break; }
        if(empty) {
            // A page the companion cannot draw (models, the game's own grids): one frame and a pointer to the controls.
            float u=unit(); panel(c,area,true);
            label(c,"On the main screen.",area.centerX(),area.centerY()-24*u,u,BLUE);
            label(c,"Use the buttons below.",area.centerX(),area.centerY()+4*u,u,BLUE);
            return;
        }
        for(Panel p:panels) {
            panel(c,p.cell,false);
            c.save(); c.clipRect(p.target); c.translate(p.target.left,p.target.top); c.scale(p.scale,p.scale); c.translate(-p.source.left,-p.source.top);
            for(DrawCommand d:p.commands) d.draw(c);
            c.restore();
        }
    }
    /** The pause Quick Select page: the companion's ring (left), the owned weapons and gadgets (right). */
    private void quickSelectPage(Canvas c,RectF area) {
        float u=unit(),gap=10*u;
        RectF ring=new RectF(area.left,area.top,area.left+area.width()*.5f,area.bottom);
        RectF list=new RectF(ring.right+gap,area.top,area.right,area.bottom);
        panel(c,ring,qsPicked>=0);
        JSONObject r=qsPage.optJSONObject("ring"); JSONArray box=array(qsPage,"box");
        for(int i=0;i<4;i++) qsBox[i]=(float)box.optDouble(i,i<2?0:200);
        RectF inner=new RectF(ring.left+8*u,ring.top+8*u,ring.right-8*u,ring.bottom-34*u);
        float pixelAspect=13f/12f,scale=Math.min((inner.width()-8*u)/((qsBox[2]+14)*pixelAspect),inner.height()/(qsBox[3]+14));
        float sx=scale*pixelAspect,x=inner.centerX()-qsBox[2]*sx/2,y=inner.centerY()-qsBox[3]*scale/2;
        qsRingBox.set(x,y,x+qsBox[2]*sx,y+qsBox[3]*scale);
        if(r!=null) {
            JSONArray d=array(r,"draws");
            c.save(); c.translate(x-qsBox[0]*sx,y-qsBox[1]*scale); c.scale(sx,scale);
            for(int i=0;i<d.length();i++) { JSONArray q=d.optJSONArray(i); if(q!=null) quad(c,q); }
            c.restore();
        }
        fittedLabel(c,qsPicked>=0?"Tap a slot":"Tap a weapon",ring.centerX(),ring.bottom-28*u,.85f*u,ring.width()-24*u,qsPicked>=0?GOLD:BLUE);
        panel(c,list,false);
        JSONArray ws=array(qsPage,"weapons");
        int cols=4,rows=Math.max(1,(ws.length()+cols-1)/cols);
        RectF grid=new RectF(list.left+10*u,list.top+10*u,list.right-10*u,list.bottom-44*u);
        float cell=Math.min(grid.width()/cols,grid.height()/Math.max(rows,4));
        qsCells.clear(); String name="";
        for(int i=0;i<ws.length();i++) {
            JSONObject wp=ws.optJSONObject(i); if(wp==null) { qsCells.add(new RectF()); continue; }
            float cx=grid.left+(i%cols+.5f)*grid.width()/cols,cy=grid.top+(i/cols+.5f)*cell;
            RectF rc=new RectF(cx-cell/2+3*u,cy-cell/2+3*u,cx+cell/2-3*u,cy+cell/2-3*u); qsCells.add(rc);
            boolean picked=wp.optInt("id")==qsPicked;
            if(picked) { name=wp.optString("name"); resetPaint(); paint.setColor(Color.rgb(38,42,43)); c.drawRect(rc,paint); }
            collectibleIcon(c,wp.optInt("key"),cx,cy,cell*.78f,false);
            resetPaint(); paint.setStyle(Paint.Style.STROKE); paint.setStrokeWidth(2*u);
            paint.setColor(picked?GOLD:wp.optInt("slot")>=0?Color.rgb(109,112,83):Color.rgb(41,48,64)); c.drawRect(rc,paint); resetPaint();
        }
        if(ws.length()==0) label(c,"No weapons yet",list.centerX(),list.centerY()-8*u,.85f*u,BLUE);
        fittedLabel(c,name,list.centerX(),list.bottom-34*u,u,list.width()-24*u,GOLD);
    }
    private void quickSelectTouch(float x,float y) {
        JSONArray ws=array(qsPage,"weapons");
        for(int i=0;i<qsCells.size() && i<ws.length();i++) if(qsCells.get(i).contains(x,y)) {
            int id=ws.optJSONObject(i).optInt("id"); qsPicked=qsPicked==id?-1:id; invalidate(); return;
        }
        JSONObject r=qsPage.optJSONObject("ring"); if(r==null || !qsRingBox.contains(x,y)) return;
        float gx=(x-qsRingBox.left)/qsRingBox.width()*qsBox[2]+qsBox[0],gy=(y-qsRingBox.top)/qsRingBox.height()*qsBox[3]+qsBox[1];
        JSONArray sl=array(r,"slots");
        for(int i=0;i<sl.length() && i<8;i++) {
            JSONObject slot=sl.optJSONObject(i); if(slot==null) continue;
            double dx=gx-slot.optDouble("x"),dy=gy-slot.optDouble("y");
            if(dx*dx+dy*dy<24*24) {
                if(qsPicked>=0) { Bridge.nativeQuickSelectAssign(i,qsPicked); qsPicked=-1; }
                else if(slot.optInt("id")>0) qsPicked=slot.optInt("id");
                invalidate(); return;
            }
        }
    }
    /** The start page: the menu as one column of rows (left), the planet's status and objective (right). */
    private void startCanvas(Canvas c,RectF area) {
        float u=unit(),gap=10*u;
        JSONArray rows=array(startPage,"rows");
        float listRight=area.left+area.width()*.56f;
        startRows.clear();
        if(rows.length()==0) {
            // A GC sub-screen (its own list on the main screen): the controls below drive it.
            RectF r=new RectF(area.left,area.top,listRight,area.bottom); panel(c,r,true);
            fittedLabel(c,startPage.optString("title","GAME MENU"),r.centerX(),r.top+14*u,1.3f*u,r.width()-24*u,GOLD);
            label(c,"On the main screen.",r.centerX(),r.centerY()-24*u,u,BLUE);
            label(c,"Use the buttons below.",r.centerX(),r.centerY()+4*u,u,BLUE);
        }
        int n=Math.max(1,rows.length());
        float rowH=(area.height()-gap*(n-1))/n;
        for(int i=0;i<rows.length();i++) {
            JSONObject row=rows.optJSONObject(i); if(row==null) continue;
            RectF r=new RectF(area.left,area.top+i*(rowH+gap),listRight,area.top+i*(rowH+gap)+rowH);
            startRows.add(r);
            boolean focus=row.optBoolean("focus");
            panel(c,r,focus);
            fittedLabel(c,row.optString("label"),r.centerX(),r.centerY()-8*1.3f*u,1.3f*u,r.width()-24*u,focus?GOLD:BLUE);
        }
        startStatus.set(listRight+gap,area.top,area.right,area.bottom);
        panel(c,startStatus,false);
        float cx=startStatus.centerX(),y=startStatus.top+12*u,width=startStatus.width()-24*u;
        fittedLabel(c,startPage.optString("planet"),cx,y,1.3f*u,width,GOLD); y+=26*u;
        fittedLabel(c,startPage.optString("location"),cx,y,.85f*u,width,BLUE); y+=30*u;
        resetPaint(); paint.setColor(Color.rgb(41,48,64)); c.drawRect(startStatus.left+12*u,y,startStatus.right-12*u,y+u,paint); y+=14*u;
        float iconX=startStatus.left+30*u,textX=startStatus.left+(startStatus.width()+30*u)/2;
        String[] names={"Bolts",gc?"Platinum Bolts":"Gold Bolts","Skill Points"};
        String[] values={String.valueOf(startPage.optInt("bolts")),
            startPage.optInt("goldFound")+" / "+startPage.optInt("goldTotal"),
            startPage.optInt("skillFound")+" / "+startPage.optInt("skillTotal")};
        int[] icons={0,startPage.optInt("boltIcon"),startPage.optInt("skillIcon")};
        for(int i=0;i<3;i++) {
            if(icons[i]!=0) collectibleIcon(c,icons[i],iconX,y+12*u,24*u,i==1 && !gc);
            label(c,names[i],textX,y,.8f*u,BLUE);
            label(c,values[i],textX,y+16*u,u,GOLD);
            y+=44*u;
        }
        String objective=startPage.optString("objective","");
        if(!objective.isEmpty() && !"null".equals(objective)) {
            float top=Math.max(y+6*u,startStatus.bottom-110*u);
            resetPaint(); paint.setColor(Color.rgb(41,48,64)); c.drawRect(startStatus.left+12*u,top,startStatus.right-12*u,top+u,paint);
            label(c,"Objective",cx,top+8*u,.85f*u,GOLD);
            startObjective.set(startStatus.left+12*u,top+30*u,startStatus.right-12*u,startStatus.bottom-12*u);
            objective(c,objective,startObjective);
        }
    }
    @Override protected void onSizeChanged(int w,int h,int oldw,int oldh) { super.onSizeChanged(w,h,oldw,oldh); panelsDirty=true; }
    private static float clamp(float v,float lo,float hi) { return Math.max(lo,Math.min(hi,v)); }
    private float gcMapScale() { return Math.min(mapBox.width(),mapBox.height())/512f*mapZoom/1.6f*2f; }
    private void sendMap() { Bridge.nativeMapView(mapZoom,centreU,centreV,follow); postInvalidateOnAnimation(); }
    private void showPage(int page) {
        companionPage=page; draggingMap=false; showingSkills=false; skillDragging=false; selectWheelPage();
        mapBox.setEmpty(); mapControls.setEmpty(); wheelBox.setEmpty();
        pagerBox.setEmpty(); skillButton.setEmpty();
        Bridge.nativeMapVisible(page!=QUICK_SELECT); invalidate();
    }
    private void selectWheelPage() {
        wheelPage=Math.min(wheelPage,pageSlots.length-1);
        int index=companionPage==QUICK_SELECT?wheelPage:0;
        slots=pageSlots[index]; draws=pageDraws[index];
    }
    private void planet(Canvas c,float cx,float cy,float size,int alpha) {
        Bitmap bitmap=gc?gcLogo:planetBitmap; if(bitmap==null) return;
        resetPaint(); paint.setAlpha(alpha);
        glyphTarget.set(cx-size/2,cy-size/2,cx+size/2,cy+size/2);
        c.drawBitmap(bitmap,null,glyphTarget,paint); resetPaint();
    }
    private void home(Canvas c) {
        float u=unit(); homeBox.set(10*u,0,60*u,39*u);
        planet(c,35*u,19.5f*u,32*u,menu && (mode!=3 || transitioning)?90:!menu && companionPage==HOME?255:190);
    }
    private void pager(Canvas c) {
        float u=unit(),x=getWidth()-35*u;
        pagerBox.set(getWidth()-64*u,0,getWidth()-8*u,39*u);
        resetPaint(); paint.setColor(GOLD);
        c.save(); c.translate(x,19.5f*u); c.scale(wheelPage==pageSlots.length-1?-u:u,u);
        pagerPath.reset();
        for(int i=0;i<2;i++) { float left=-14+i*14; pagerPath.moveTo(left,-10); pagerPath.lineTo(left+12,0); pagerPath.lineTo(left,10); pagerPath.close(); }
        c.drawPath(pagerPath,paint); c.restore(); resetPaint();
    }
    /** Going Commando's ring: eight slots on a steel band, the held weapon lit orange, its name and ammo inside. */
    private void gcRing(Canvas c,RectF area) {
        float u=unit(),scale=Math.min(area.width(),area.height())/(boxH+20);
        float x=area.centerX()-boxW*scale/2,y=area.centerY()-boxH*scale/2;
        wheelBox.set(x,y,x+boxW*scale,y+boxH*scale);
        float cx=wheelBox.centerX(),cy=wheelBox.centerY(),r=72*scale,cell=22*scale;
        resetPaint(); paint.setAntiAlias(true);
        paint.setStyle(Paint.Style.STROKE); paint.setStrokeWidth(30*scale); paint.setColor(GC_STEEL); c.drawCircle(cx,cy,r,paint);
        paint.setStrokeWidth(2*scale); paint.setColor(Color.argb(150,84,214,255)); c.drawCircle(cx,cy,r+15*scale,paint); c.drawCircle(cx,cy,r-15*scale,paint);
        paint.setStyle(Paint.Style.FILL); paint.setColor(GC_DEEP); c.drawCircle(cx,cy,r-24*scale,paint);
        paint.setStyle(Paint.Style.STROKE); paint.setColor(GC_CYAN); paint.setStrokeWidth(2*scale); c.drawCircle(cx,cy,r-24*scale,paint);
        JSONObject held=null;
        for(int i=0;i<slots.length();i++) {
            JSONObject sl=slots.optJSONObject(i); if(sl==null) continue;
            float sx=x+(float)sl.optDouble("x")*scale,sy=y+(float)sl.optDouble("y")*scale;
            boolean on=sl.optInt("id")>0 && sl.optBoolean("selected");
            if(on) held=sl;
            RectF r2=new RectF(sx-cell,sy-cell,sx+cell,sy+cell);
            resetPaint(); paint.setAntiAlias(true); paint.setColor(on?Color.rgb(60,40,10):Color.rgb(12,22,34)); c.drawRoundRect(r2,6*scale,6*scale,paint);
            Bitmap b=textures.get(sl.optInt("key"));
            if(b!=null) { resetPaint(); if(sl.optInt("id")>0 && !sl.optBoolean("enabled")) paint.setAlpha(120); glyphTarget.set(sx-cell*.85f,sy-cell*.85f,sx+cell*.85f,sy+cell*.85f); c.drawBitmap(b,null,glyphTarget,paint); }
            resetPaint(); paint.setAntiAlias(true); paint.setStyle(Paint.Style.STROKE); paint.setStrokeWidth((on?3:1.5f)*scale);
            paint.setColor(on?GC_ORANGE:Color.argb(170,84,214,255)); c.drawRoundRect(r2,6*scale,6*scale,paint); resetPaint();
        }
        if(held==null) for(int i=0;i<slots.length() && held==null;i++) { JSONObject sl=slots.optJSONObject(i); if(sl!=null && sl.optInt("id")>0) held=sl; }
        if(held!=null) {
            float inner=(r-30*scale)*2;
            fittedLabel(c,held.optString("name"),cx,cy-22*scale,scale*.9f,inner,GC_CYAN);
            int ammo=held.optInt("ammo",-1),max=held.optInt("max");
            if(ammo>=0) label(c,ammo+"/"+max,cx,cy+2*scale,scale*1.1f,ammo==0?Color.rgb(255,80,60):Color.rgb(120,255,140));
        }
        resetPaint();
    }
    private void quickSelect(Canvas c,RectF area) {
        if(gc) { gcRing(c,area); return; }
        float pixelAspect=13f/12f,scale=Math.min((area.width()-8*unit())/((boxW+14)*pixelAspect),area.height()/(boxH+14));
        float sx=scale*pixelAspect,x=area.centerX()-boxW*sx/2,y=area.centerY()-boxH*scale/2;
        wheelBox.set(x,y,x+boxW*sx,y+boxH*scale);
        c.save(); c.translate(x-originX*sx,y-originY*scale); c.scale(sx,scale);
        for(int i=0;i<draws.length();i++) { JSONArray d=draws.optJSONArray(i); if(d!=null) quad(c,d); }
        c.restore();
    }
    private void collectibleIcon(Canvas c,int key,float cx,float cy,float size,boolean gold) {
        Bitmap bitmap=textures.get(key); if(bitmap==null) return;
        resetPaint(); if(gold) modulate(180,135,36,128);
        float scale=size/Math.max(bitmap.getWidth(),bitmap.getHeight());
        float w=bitmap.getWidth()*scale,h=bitmap.getHeight()*scale;
        glyphTarget.set(cx-w/2,cy-h/2,cx+w/2,cy+h/2);
        c.drawBitmap(bitmap,null,glyphTarget,paint); resetPaint();
    }
    private void collectibleHeader(Canvas c) {
        float u=unit(),right=getWidth()-12*u;
        float goldLeft=right-184*u,skillLeft=right-90*u;
        skillButton.set(skillLeft,0,right,39*u);
        if(showingSkills) { resetPaint(); paint.setColor(Color.rgb(38,42,43)); c.drawRect(skillButton,paint); }
        collectibleIcon(c,collectibleInfo.optInt("boltIcon"),goldLeft+18*u,20*u,30*u,!gc);
        label(c,collectibleInfo.optInt("goldFound")+"/"+collectibleInfo.optInt("goldTotal"),goldLeft+59*u,13*u,u,GOLD);
        collectibleIcon(c,collectibleInfo.optInt("skillIcon"),skillLeft+18*u,20*u,30*u,false);
        label(c,collectibleInfo.optInt("skillFound")+"/"+collectibleInfo.optInt("skillTotal"),skillLeft+60*u,13*u,u,GOLD);
        resetPaint(); paint.setColor(showingSkills?GOLD:BLUE);
        c.drawRect(skillLeft+8*u,36*u,right-8*u,37*u,paint);
    }
    private ArrayList<String> wrapSkill(String text,float scale,float width) {
        ArrayList<String> lines=new ArrayList<>(); String line="";
        for(String word:text.split("\\s+")) {
            String next=line.isEmpty()?word:line+" "+word;
            if(!line.isEmpty() && textWidth(next,scale)>width) { lines.add(line); line=word; }
            else line=next;
        }
        if(!line.isEmpty()) lines.add(line); return lines;
    }
    private void skillsCanvas(Canvas c,RectF area) {
        float u=unit(); panel(c,area,true);
        skillBack.set(area.right-120*u,area.top+5*u,area.right-8*u,area.top+49*u);
        float titleLeft=area.left+10*u,titleRight=skillBack.left-8*u;
        fittedLabel(c,mapTitle,(titleLeft+titleRight)/2,area.top+9*u,u,titleRight-titleLeft,BLUE);
        fittedLabel(c,"SKILL POINTS "+collectibleInfo.optInt("skillFound")+"/"+skillRows.size(),
            (titleLeft+titleRight)/2,area.top+29*u,.9f*u,titleRight-titleLeft,GOLD);
        label(c,"< Map",skillBack.centerX(),skillBack.top+13*u,.95f*u,BLUE);
        skillViewport.set(area.left+10*u,area.top+57*u,area.right-10*u,area.bottom-10*u);
        if(skillRows.isEmpty()) {
            objective(c,"There are no skill points on this planet.",new RectF(skillViewport.left,skillViewport.centerY()-10*u,skillViewport.right,skillViewport.bottom));
            skillMaxScroll=0; skillList.bound(0); return;
        }
        float y=skillViewport.top;
        for(SkillRow row:skillRows) {
            float scale=.98f*u,width=skillViewport.width()-40*u;
            if(row.lines==null || row.textScale!=scale || row.textWidth!=width) {
                row.lines=wrapSkill(row.instruction,scale,width); row.textScale=scale; row.textWidth=width;
            }
            float height=44*u+(skillList.selected==row.id?(row.lines.size()*19+18)*u:0);
            row.bounds.set(skillViewport.left,y,skillViewport.right-6*u,y+height); y+=height+9*u;
        }
        skillMaxScroll=Math.max(0,y-9*u-skillViewport.bottom); skillList.bound(skillMaxScroll);
        c.save(); c.clipRect(skillViewport); c.translate(0,-skillList.scroll);
        for(int i=0;i<skillRows.size();i++) {
            SkillRow row=skillRows.get(i); RectF r=row.bounds; boolean expanded=skillList.selected==row.id;
            panel(c,r,expanded);
            collectibleIcon(c,collectibleInfo.optInt(row.complete?"checkIcon":"skillIcon"),r.left+20*u,r.top+22*u,26*u,false);
            float left=r.left+42*u,right=r.right-105*u;
            fittedLabel(c,row.name,(left+right)/2,r.top+14*u,1.05f*u,right-left,expanded?GOLD:BLUE);
            label(c,row.complete?"DONE":"TO DO",r.right-62*u,r.top+14*u,.75f*u,row.complete?GOLD:BLUE);
            label(c,expanded?"-":"+",r.right-17*u,r.top+12*u,u,BLUE);
            if(expanded) {
                float lineY=r.top+46*u;
                for(String text:row.lines) { fittedLabel(c,text,r.centerX(),lineY,.98f*u,r.width()-30*u,BLUE); lineY+=19*u; }
            }
        }
        c.restore();
        if(skillMaxScroll>0) {
            float thumb=skillViewport.height()*skillViewport.height()/(skillViewport.height()+skillMaxScroll);
            float top=skillViewport.top+(skillViewport.height()-thumb)*skillList.scroll/skillMaxScroll;
            resetPaint(); paint.setColor(BLUE); c.drawRect(skillViewport.right-3*u,top,skillViewport.right,top+thumb,paint);
        }
    }
    private void showSkills(boolean show) {
        showingSkills=show; skillDragging=false; draggingMap=false;
        mapBox.setEmpty(); mapControls.setEmpty(); wheelBox.setEmpty();
        Bridge.nativeMapVisible(!show && companionPage!=QUICK_SELECT); invalidate();
    }
    private boolean skillTouch(MotionEvent e) {
        int action=e.getActionMasked(); float x=e.getX(),y=e.getY();
        if(action==MotionEvent.ACTION_DOWN) {
            skillDownX=x; skillDownY=y; skillStartScroll=skillList.scroll; skillMoved=false;
            if(skillBack.contains(x,y)) { showSkills(false); performClick(); return true; }
            skillDragging=skillViewport.contains(x,y);
        } else if(action==MotionEvent.ACTION_MOVE && skillDragging) {
            skillMoved|=Math.hypot(x-skillDownX,y-skillDownY)>6*unit();
            if(skillMoved) { skillList.drag(skillStartScroll+skillDownY-y,skillMaxScroll); postInvalidateOnAnimation(); }
        } else if(action==MotionEvent.ACTION_UP && skillDragging) {
            if(!skillMoved && Math.hypot(x-skillDownX,y-skillDownY)<6*unit() && skillViewport.contains(x,y)) {
                for(SkillRow row:skillRows) if(row.bounds.contains(x,y+skillList.scroll)) { skillList.toggle(row.id); performClick(); invalidate(); break; }
            }
            skillDragging=false;
        } else if(action==MotionEvent.ACTION_CANCEL || action==MotionEvent.ACTION_POINTER_DOWN) { skillDragging=false; skillMoved=true; }
        return true;
    }
    @Override protected void onDraw(Canvas c) {
        float u=unit(),w=getWidth(),h=getHeight(),bottom=h-footer();
        c.drawColor(gc?GC_DEEP:Color.rgb(8,8,16));
        pagerBox.setEmpty(); skillButton.setEmpty();
        if(!menu && (!enabled || !gc && draws.length()==0)) {
            homeBox.setEmpty(); wheelBox.setEmpty(); mapBox.setEmpty(); mapControls.setEmpty();
            planet(c,w/2,h/2,96*u,255);
            if(mode==1 || mode==2 || mode==6) label(c,"Skip",w/2,h-30*u,u,BLUE);
            return;
        }
        String title="QUICK SELECT "+(wheelPage+1)+" / "+pageSlots.length;
        boolean progressHeader=!menu && companionPage!=QUICK_SELECT && collectibleInfo.has("level");
        float titleLeft=64*u,titleRight=progressHeader?w-202*u:w-64*u;
        fittedLabel(c,menu?(gc?"MEGACORP - GAME MENU":"GADGETRON - GAME MENU"):companionPage==QUICK_SELECT?title:gc?"MEGACORP":"GADGETRON",
            (titleLeft+titleRight)/2,12*u,1.2f*u,titleRight-titleLeft,GOLD);
        if(progressHeader) collectibleHeader(c);
        home(c);
        if(!menu && companionPage==QUICK_SELECT) pager(c);
        resetPaint(); paint.setColor(Color.rgb(112,112,64)); c.drawRect(16*u,39*u,w-16*u,41*u,paint);
        RectF area=bodyArea; area.set(16*u,50*u,w-16*u,bottom-10*u);
        if(menu && startPage!=null) startCanvas(c,area);
        else if(menu && qsPage!=null) quickSelectPage(c,area);
        else if(menu) menuCanvas(c,area);
        else if(showingSkills) skillsCanvas(c,area);
        else if(companionPage==MAP) liveMap(c,area);
        else if(companionPage==QUICK_SELECT) quickSelect(c,area);
        else {
            // The map receives most of the body, beside the original quick-select ring.
            boolean wide=area.width()>area.height();
            if(wide) {
                mapArea.set(area.left+area.width()*.43f,area.top,area.right,area.bottom);
                ringArea.set(area.left,area.top,mapArea.left-8*u,area.bottom);
            } else {
                mapArea.set(area.left,area.top+area.height()*.43f,area.right,area.bottom);
                ringArea.set(area.left,area.top,area.right,mapArea.top-8*u);
            }
            quickSelect(c,ringArea); liveMap(c,mapArea);
        }
        resetPaint(); paint.setColor(Color.rgb(112,112,64)); c.drawRect(16*u,bottom,w-16*u,bottom+u,paint);
        if(menu && startFooter()) label(c,"Resume",w/2,bottom+12*u,u,BLUE);
        else if(menu && qsPage!=null) { label(c,"Back",w/4,bottom+12*u,u,BLUE); label(c,"Resume",w*3/4,bottom+12*u,u,BLUE); }
        else if(menu) {
            for(int i=0;i<NAV.length;i++) {
                int row=i<6?0:1,col=i<6?i:i-6,n=row==0?6:4;
                float cell=w/n; label(c,i<4?GC_NAV[i]:NAV[i],cell*(col+.5f),bottom+(row*36+10)*u,u,BLUE);
            }
        } else {
            for(int i=0;i<3;i++) label(c,i==2 && (mode==1 || mode==2 || mode==6)?"Skip":GAME_NAV[i],w/3*(i+.5f),bottom+12*u,u,i==0&&companionPage==QUICK_SELECT || i==1&&companionPage==MAP?GOLD:BLUE);
        }
    }
    @Override public boolean onTouchEvent(MotionEvent e) {
        float x=e.getX(),y=e.getY(),bottom=getHeight()-footer(); int action=e.getActionMasked();
        if(action==MotionEvent.ACTION_UP || action==MotionEvent.ACTION_CANCEL) {
            handler.removeCallbacks(repeatArrow); handler.removeCallbacks(pressArrow); heldArrow=0;
            if(repeatingArrow || action==MotionEvent.ACTION_CANCEL) Bridge.nativeMenuButton(0);
            repeatingArrow=false;
        }
        if(!menu && (!enabled || !gc && draws.length()==0)) {
            if(action==MotionEvent.ACTION_DOWN && y>=bottom && (mode==1 || mode==2 || mode==6)) {
                Bridge.nativeMenuButton(0x800); performClick();
            }
            return true;
        }
        if(!menu && companionPage==QUICK_SELECT && action==MotionEvent.ACTION_DOWN) {
            if(pagerBox.contains(x,y)) {
                downX=x; downY=y;
                wheelPage=(wheelPage+1)%pageSlots.length; selectWheelPage();
                wheelBox.setEmpty(); invalidate(); performClick(); return true;
            }
        }
        if(action==MotionEvent.ACTION_DOWN && homeBox.contains(x,y)) {
            downX=x; downY=y;
            if(!menu || mode==3 && !transitioning) {
                showPage(HOME);
                if(menu) Bridge.nativeMenuButton(0x800);
                performClick();
            }
            return true;
        }
        if(!menu && action==MotionEvent.ACTION_DOWN && skillButton.contains(x,y)) {
            showSkills(!showingSkills); performClick(); return true;
        }
        if(!menu && showingSkills && (skillDragging || y<bottom)) return skillTouch(e);
        if(!menu && companionPage!=QUICK_SELECT && action==MotionEvent.ACTION_DOWN && mapControls.contains(x,y)) {
            int control=Math.min(2,(int)((x-mapControls.left)/mapControls.width()*3));
            if(control==1) { follow=true; centreU=heroU; centreV=heroV; }
            else mapZoom=clamp(mapZoom*(control==0?1/1.25f:1.25f),.65f,4);
            draggingMap=false; sendMap(); performClick(); return true;
        }
        if(!menu && companionPage!=QUICK_SELECT && action==MotionEvent.ACTION_DOWN && mapBox.contains(x,y) && (!mapCommands.isEmpty() || gc && gcMapKey!=0)) {
            draggingMap=true; pinchedMap=false; panU=centreU; panV=centreV; downX=x; downY=y;
        }
        if(draggingMap && !menu) {
            pinch.onTouchEvent(e);
            if(action==MotionEvent.ACTION_MOVE && !pinchedMap && Math.hypot(x-downX,y-downY)>4*unit()) {
                follow=false;
                if(gc) {
                    // The GC map's scale (gcMapScale(), as liveMap draws it): the drag moves the map under the finger.
                    float px=512*gcMapScale();
                    centreU=clamp(panU-(x-downX)/px,0,1); centreV=clamp(panV-(y-downY)/px,0,1);
                } else {
                centreU=MapTransform.pan(panU,x-downX,mapZoom,mapScale,mapMirror);
                centreV=MapTransform.pan(panV,y-downY,mapZoom,mapScale,false);
                }
                sendMap();
            }
            if(action==MotionEvent.ACTION_UP || action==MotionEvent.ACTION_CANCEL) draggingMap=false;
            return true;
        }
        if(action==MotionEvent.ACTION_DOWN) {
            downX=x; downY=y;
            if(y>=bottom) {
                if(menu && startFooter()) Bridge.nativeMenuButton(0x800);
                else if(menu && qsPage!=null) Bridge.nativeMenuButton(x<getWidth()/2f?0x10:0x800);
                else if(menu) {
                    int row=y<bottom+36*unit()?0:1,n=row==0?6:4;
                    int i=Math.max(0,Math.min(n-1,(int)(x/getWidth()*n)))+(row==0?0:6);
                    Bridge.nativeMenuButton(KEYS[i]);
                    if(i<4) { heldArrow=KEYS[i]; handler.postDelayed(repeatArrow,continuousArrows && (heldArrow & 0xa000)!=0?100:150); }
                } else {
                    int i=Math.max(0,Math.min(2,(int)(x/getWidth()*3)));
                    if(i<2) showPage(i==0?QUICK_SELECT:MAP);
                    else Bridge.nativeMenuButton(0x800);
                    invalidate();
                }
                performClick(); return true;
            }
            if(!menu && companionPage!=MAP && enabled && wheelBox.contains(x,y)) {
                float gx=(x-wheelBox.left)/wheelBox.width()*boxW+originX,gy=(y-wheelBox.top)/wheelBox.height()*boxH+originY;
                for(int i=0;i<slots.length();i++) {
                    JSONObject slot=slots.optJSONObject(i); if(slot==null) continue;
                    double dx=gx-slot.optDouble("x"),dy=gy-slot.optDouble("y");
                    if(dx*dx+dy*dy<24*24) {
                        if(slot.optBoolean("enabled")) Bridge.nativeSelect(i+(companionPage==QUICK_SELECT?wheelPage*8:0),slot.optInt("id"),generation);
                        performClick(); break;
                    }
                }
            }
        }
        if(action==MotionEvent.ACTION_UP && menu && startPage!=null && downY<bottom && Math.hypot(x-downX,y-downY)<16*unit()) {
            JSONArray rows=array(startPage,"rows");
            for(int i=0;i<startRows.size() && i<rows.length();i++) if(startRows.get(i).contains(x,y)) {
                JSONArray at=rows.optJSONObject(i).optJSONArray("touch");
                if(at!=null) Bridge.nativeMenuTouch(page,(float)at.optDouble(0),(float)at.optDouble(1));
                performClick(); break;
            }
            return true;
        }
        if(action==MotionEvent.ACTION_UP && menu && qsPage!=null && downY<bottom && Math.hypot(x-downX,y-downY)<16*unit()) {
            quickSelectTouch(x,y); performClick(); return true;
        }
        // Modal save dialogs use the footer controls, not the page's underlying hit regions.
        if(action==MotionEvent.ACTION_UP && menu && mode==3 && !transitioning && downY>=50*unit() && downY<bottom && Math.hypot(x-downX,y-downY)<16*unit()) {
            for(Panel p:panels) if(p.target.contains(x,y)) {
                Bridge.nativeMenuTouch(page,p.source.left+(x-p.target.left)/p.scale,p.source.top+(y-p.target.top)/p.scale);
                performClick(); break;
            }
        }
        return true;
    }
    @Override public boolean performClick() { super.performClick(); return true; }
}
