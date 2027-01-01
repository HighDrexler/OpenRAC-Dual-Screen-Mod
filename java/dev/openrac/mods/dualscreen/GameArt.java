package dev.openrac.mods.dualscreen;

import android.graphics.*;

/**
 * Up Your Arsenal's and Deadlocked's own font and menu shapes (companion/src/art.rs, whose list of numbers this reads):
 * flat shapes in the game's colours, stretched as the games stretch them, their edges sliding apart.
 */
final class GameArt {
    static final int PANEL=1,ROW=2,ROW_ON=3,HEADER=4,RING=5,CELL=6,CORNER_TOP=7,CORNER_BOTTOM=8,FRAME=9;
    /** The game's text, its text picked out, its lines, a fill, the background. */
    final int text,strong,line,fill,back;
    private final int[] data;
    private final int glyphs;
    private final int[] shapes=new int[16];
    private final Path path=new Path();
    private final Paint ink=new Paint(Paint.ANTI_ALIAS_FLAG);
    private float[] points=new float[0];
    /** The capitals' height and top in the font's pixels. */
    final float capital,capitalTop;

    GameArt(int[] d) {
        data=d; text=d[0]; strong=d[1]; line=d[2]; fill=d[3]; back=d[4]; glyphs=d[5];
        capital=height('H'); capitalTop=top('H');
        int at=6+glyphs*7,count=d[at++];
        for(int i=0;i<count;i++) {
            if(d[at]>0 && d[at]<shapes.length) shapes[d[at]]=at;
            int layers=d[at+5]; at+=6;
            for(int j=0;j<layers;j++) { at+=3+d[at+2]*2; at+=1+d[at]; }
        }
    }
    /** The number of a character's glyph: the games' own characters past the plain ones are U+E000 on. */
    private int glyph(char c) { int i=c>=0xE000 && c<0xF900?c-0xE000:c; return 6+(i<glyphs?i:' ')*7; }
    int u(char c) { return data[glyph(c)]; }
    int v(char c) { return data[glyph(c)+1]; }
    int width(char c) { return data[glyph(c)+2]; }
    int height(char c) { return data[glyph(c)+3]; }
    float lead(char c) { return data[glyph(c)+4]/4f; }
    float top(char c) { return data[glyph(c)+5]/4f; }
    float advance(char c) { return data[glyph(c)+6]/4f; }

    boolean has(int shape) { return shapes[shape]!=0; }
    float shapeWidth(int shape) { int at=shapes[shape]; return (data[at+3]-data[at+1])/16f; }
    float shapeHeight(int shape) { int at=shapes[shape]; return (data[at+4]-data[at+2])/16f; }

    /** Draws a shape `scale` times its size, stretched to `to`: what is left of `split` of its width stays with the left edge. */
    void stretch(Canvas c,int shape,RectF to,float scale,float split) {
        int at=shapes[shape]; if(at==0) return;
        float l=data[at+1]/16f,t=data[at+2]/16f,r=data[at+3]/16f,b=data[at+4]/16f;
        draw(c,at,scale,l+(r-l)*split,(t+b)/2,to.left-l*scale,to.right-r*scale,to.top-t*scale,to.bottom-b*scale);
    }
    /** Draws a shape with its own origin at (x, y). */
    void at(Canvas c,int shape,float x,float y,float scale) {
        int at=shapes[shape]; if(at!=0) draw(c,at,scale,0,0,x,x,y,y);
    }
    private void draw(Canvas c,int at,float s,float midX,float midY,float left,float right,float up,float down) {
        int layers=data[at+5]; at+=6;
        for(int j=0;j<layers;j++) {
            int n=data[at+2]; boolean lines=data[at+1]!=0; ink.setColor(data[at]); at+=3;
            if(points.length<n*2) points=new float[n*2];
            for(int i=0;i<n;i++,at+=2) {
                float x=data[at]/16f,y=data[at+1]/16f;
                points[i*2]=x*s+(x<midX?left:right); points[i*2+1]=y*s+(y<midY?up:down);
            }
            int count=data[at++],step=lines?2:3;
            path.reset();
            for(int i=0;i+step<=count;i+=step) for(int k=0;k<step;k++) {
                int p=data[at+i+k]*2;
                if(k==0) path.moveTo(points[p],points[p+1]); else path.lineTo(points[p],points[p+1]);
                if(k==2) path.close();
            }
            at+=count;
            ink.setStyle(lines?Paint.Style.STROKE:Paint.Style.FILL); ink.setStrokeWidth(Math.max(1,s));
            c.drawPath(path,ink);
        }
    }
}
