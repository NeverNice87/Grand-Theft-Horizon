// Rebuild the large Classic masters. No font or Cairo needed in game.
// Then run tools/pack-hud.py to refresh assets/hud.pak.
// cc -O2 -Wall checks/hud_art.c $(pkg-config --cflags --libs cairo freetype2) -o target/hud_art
// target/hud_art /usr/share/fonts/TTF/OpenSans-CondensedExtraBold.ttf
#include <assert.h>
#include <stdio.h>
#include <cairo-ft.h>
#include <ft2build.h>
#include FT_FREETYPE_H
static cairo_surface_t *surface;
static cairo_t *cr;
static cairo_font_face_t *face;
static void begin(int w,int h) {
    surface=cairo_image_surface_create(CAIRO_FORMAT_ARGB32,8*w,8*h);
    cr=cairo_create(surface);
    cairo_scale(cr,8,8);
    cairo_set_fill_rule(cr,CAIRO_FILL_RULE_EVEN_ODD);
    cairo_set_line_join(cr,CAIRO_LINE_JOIN_ROUND);
    cairo_set_line_cap(cr,CAIRO_LINE_CAP_ROUND);
}
static void finish(const char *id,double outline) {
    if(outline>0) {
        cairo_set_line_width(cr,2*outline);
        cairo_set_source_rgb(cr,0.038,0.032,0.056);
        cairo_stroke_preserve(cr);
    }
    cairo_set_source_rgb(cr,1,1,1);
    cairo_fill(cr);
    assert(cairo_status(cr)==CAIRO_STATUS_SUCCESS);
    char file[96];snprintf(file,sizeof file,"assets/%s.png",id);
    assert(cairo_surface_write_to_png(surface,file)==CAIRO_STATUS_SUCCESS);
    cairo_destroy(cr);cairo_surface_destroy(surface);
}
static void label(const char* id,const char *text,int w,int h,double margin,double edge){
    begin(w,h);
    cairo_set_font_face(cr,face);
    cairo_set_font_size(cr,100);
    cairo_move_to(cr,0,0);
    cairo_text_path(cr,text);
    double x,y,x2,y2;
    cairo_path_extents(cr,&x,&y,&x2,&y2);
    cairo_new_path(cr);
    cairo_save(cr);
    cairo_translate(cr,margin,margin);
    cairo_scale(cr,(w-2*margin)/(x2-x),(h-2*margin)/(y2-y));
    cairo_move_to(cr,-x,-y);
    cairo_text_path(cr,text);
    cairo_restore(cr);
    finish(id,edge);
}
static void m(double x,double y){cairo_move_to(cr,x,y);}
static void l(double x,double y){cairo_line_to(cr,x,y);}
static void c(double a,double b,double d,double e,double x,double y){cairo_curve_to(cr,a,b,d,e,x,y);}
static void z(void){cairo_close_path(cr);}
static void box(double a,double b,double w,double h,double r){
    m(a+r,b);l(a+w-r,b);c(a+w,b,a+w,b,a+w,b+r);
    l(a+w,b+h-r);c(a+w,b+h,a+w,b+h,a+w-r,b+h);
    l(a+r,b+h);c(a,b+h,a,b+h,a,b+h-r);l(a,b+r);c(a,b,a,b,a+r,b);z();
}
// Compact, tabular numerals on a 23 by 34 grid. Each stroke sits
// inside its own transparent cell, independent of the host font atlas.
static void number(int n,int small){
    if(small){begin(31,42);cairo_translate(cr,5,4);cairo_scale(cr,21./23.,1);}
    else {begin(27,38);cairo_translate(cr,2,2);}
    switch(n){
    case 0:
        box(0,0,23,34,6);box(8.5,7,6,20,1.4);break;
    case 1:
        m(2,7);l(9,0);l(17,0);l(17,27);l(22,27);l(22,34);l(2,34);l(2,27);l(8,27);l(8,10);l(2,14);z();break;
    case 2:
        m(0,11);l(0,6);c(0,1.8,1.8,0,6,0);l(17,0);c(21.3,0,23,1.7,23,6);
        l(23,14);c(23,17,22,18.3,19,19.5);l(8.5,23.5);l(8.5,27);l(23,27);
        l(23,34);l(0,34);l(0,22);c(0,19,1,17.5,4,16.3);l(14.5,12);l(14.5,7);l(8.5,7);l(8.5,11);z();break;
    case 3:
        m(0,10.5);l(0,6);c(0,2,2,0,6,0);l(17,0);c(21,0,23,2,23,6);l(23,12);
        c(23,15,21,16.3,18.5,16.7);c(21,17.3,23,18.5,23,22);l(23,28);c(23,32,21,34,17,34);
        l(6,34);c(2,34,0,32,0,28);l(0,23);l(8.5,23);l(8.5,27);l(14.5,27);
        l(14.5,20);l(6,20);l(6,13.5);l(14.5,13.5);l(14.5,7);l(8.5,7);l(8.5,10.5);z();break;
    case 4:
        m(7,0);l(15,0);l(7.5,19.5);l(12,19.5);l(12,11);l(20.5,11);l(20.5,19.5);l(23,19.5);
        l(23,26.5);l(20.5,26.5);l(20.5,34);l(12,34);l(12,26.5);l(0,26.5);l(0,18);z();break;
    case 5:
        m(.5,0);l(22.5,0);l(22.5,7);l(8.5,7);l(8.5,13);c(11,12,12,12,14,12);
        l(17,12);c(21,12,23,14,23,18);l(23,28);c(23,32,21,34,17,34);l(6,34);
        c(2,34,0,32,0,28);l(0,23);l(8.5,23);l(8.5,27);l(14.5,27);l(14.5,19);l(8.5,19);l(8,20.5);l(.5,20.5);z();break;
    case 6: case 9:
        if(n==9){cairo_translate(cr,23,34);cairo_scale(cr,-1,-1);}
        m(23,10);l(14.5,10);l(14.5,7);l(8.5,7);l(8.5,14);c(10,13,12,12.5,14,12.5);
        l(17,12.5);c(21,12.5,23,14,23,18.5);l(23,28);c(23,32,21,34,17,34);l(6,34);
        c(2,34,0,32,0,28);l(0,6);c(0,2,2,0,6,0);l(17,0);c(21,0,23,2,23,6);z();box(8.5,19,6,8,1);break;
    case 7:
        m(0,0);l(23,0);l(23,7);l(13.5,34);l(4,34);l(14.5,7);l(0,7);z();break;
    case 8:
        m(0,6);c(0,2,2,0,6,0);l(17,0);c(21,0,23,2,23,6);l(23,12);
        c(23,15,21,16,19,16.5);c(21,17,23,18.5,23,21.5);l(23,28);c(23,32,21,34,17,34);
        l(6,34);c(2,34,0,32,0,28);l(0,21.5);c(0,18.5,2,17,4,16.5);c(2,16,0,15,0,12);z();
        box(8.5,6.7,6,6.9,1.1);box(8.5,19.8,6,7.5,1.1);break;
    }
    char id[16];snprintf(id,sizeof id,small?"small%d":"%d",n);finish(id,small?3.5:1.75);
}
static void lamps(void){
    for(int right=0;right<2;right++){
        begin(24,18);
        if(right){cairo_translate(cr,24,0);cairo_scale(cr,-1,1);}
        m(1.7,9);l(11,1.7);l(11,6.2);l(22.5,6.2);l(22.5,11.8);l(11,11.8);l(11,16.3);z();
        finish(right?"right":"left",1.35);
    }
    for(int high=0;high<2;high++){
        begin(25,19);
        m(12,2);c(18,2,23.5,4,23.5,9.5);c(23.5,15,18,17,12,17);c(10.5,14,10.5,5,12,2);z();
        m(14,5);c(18,5,20.5,6.5,20.5,9.5);c(20.5,12.5,18,14,14,14);c(13.5,12,13.5,7,14,5);z();
        for(int y=3;y<=13;y+=5){int d=high?0:2;
            m(1.5,y+d);l(9,y);l(9,y+2.4);l(1.5,y+2.4+d);z();}
        finish(high?"high":"low",1.15);
    }
}
int main(int argc,char **argv){
    FT_Library lib;FT_Face f;assert(argc==2);
    assert(!FT_Init_FreeType(&lib));assert(!FT_New_Face(lib,argv[1],0,&f));
    face=cairo_ft_font_face_create_for_ft_face(f,FT_LOAD_NO_HINTING);
    for(int i=0;i<10;i++){number(i,0);number(i,1);}
    label("N","N",28,38,2,1.75);label("R","R",28,38,2,1.75);
    label("M","M",16,15,.5,0);label("A","A",13,15,.5,0);
    label("kmh","KM/H",49,22,2,1.85);
    label("mph","MPH",49,22,2,1.85);
    label("rpm","RPM",49,19,2,1.8);
    label("gears","G",14,19,2,1.8);
    label("guard","SHIFT BLOCKED",134,20,2,1.8);
    begin(27,38);box(3,15,21,8,1);finish("dash",1.7);
    lamps();
    cairo_font_face_destroy(face);FT_Done_Face(f);FT_Done_FreeType(lib);
}
