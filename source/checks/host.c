// Offline integration check, no game or controller required.
// cc -Ivendor/pengvin-mod/include checks/host.c -ldl -o /tmp/grand-theft-horizon-check
// /tmp/grand-theft-horizon-check target/release/libgrand_theft_horizon.so
#include <pengvin_mod.h>
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include <dlfcn.h>
#include <unistd.h>
#include <stdlib.h>
typedef pengvin_utf8_t Txt;
static pengvin_mod_callbacks_t mod;
static pengvin_hook_callback_fn pre,post;
static uintptr_t user;
static pengvin_action_fn toggle,airport,upshift,downshift;
static uint32_t share_id;
static bool key_s;
static uintptr_t token;
static bool flags[40],pause_game,keyboard,high,low,turn[2],passenger;
static uint32_t mouse, next, game_time;
static uint32_t custom_id,manual_id,mode_changes;
static uint32_t race_id,mph_id,holster_id,hud_id,weapon=0x362C337E,holsters,weapon_queries;
static bool on_foot,overridden[2];
static uint32_t selector, mode_writes, beam_writes;
static float speed=25.f,gas=-1.f,brake=-1.f;
static float engine_rad_s=300.f;
static int gas_calls,brake_calls;
static bool flash;
static uint32_t cam_id,reverse_id,cam_writes,cam_queries;
static int64_t cam_lag=10,reverse_lag=10;
static uint32_t return_id,auto_return_id;
static int64_t return_speed;
static uint64_t blocked_cam;
static float forward_speed=18.f;
static bool trunk_open;
static float player_x=2.f;
static bool reverse_lit;
static bool interior,faded,prompt,engine=true,frozen,weapon_object,ignore_selection,shooting;
static bool motorcycle;
static pengvin_native_watch_desc_t shop,list_open,list_close,phone_watches[3];
static bool shop_supported=true;
static uint64_t watch_shop(uintptr_t ctx,const pengvin_native_watch_desc_t *d){
    assert(d->size==sizeof(*d) && !d->pre && d->post);
    if(!shop_supported)return 0;
    const uint64_t watched[]={0x11D6124E121B891AULL,0x74EC2C525D399F5CULL,0xA6F162820AC173A1ULL};
    for(int i=0;i<3;i++)if(d->hash==watched[i]){phone_watches[i]=*d;return 20+i;}
    if(d->hash==0x99E3B31A96BBCDB7ULL){list_open=*d;return 18;}
    if(d->hash==0x147BAA06E0592E15ULL){list_close=*d;return 19;}
    assert(d->hash==0x1AA4540B8F029320ULL);
    shop=*d;
    return 17;
}
static bool unwatch_shop(uintptr_t ctx,uint64_t id){
    if(id>=20 && id<23){assert(phone_watches[id-20].post);phone_watches[id-20].post=NULL;return true;}
    if(id==18){assert(list_open.post);list_open.post=NULL;return true;}
    if(id==19){assert(list_close.post);list_close.post=NULL;return true;}
    assert(id==17 && shop.post);
    shop.post=NULL;
    return true;
}
static void shop_menu(uint64_t open){
    shop.post(shop.user,shop.hash,&open,1,NULL);
}
static bool holstered;
static uint32_t held_only;
static int taps;
static uintptr_t active_cam=0x60000000,director=0x61000000,cam_user;
static const uint64_t *cam_gate;
static pengvin_hook_callback_fn camera_before;
static int sites;
static uint32_t entity_id=0x40003;
static float body_pose[16]={1,0,0,0, 0,1,0,0, 0,0,1,0, 12,12,0,0};
static float cam_pose[16];
static uint8_t testbox[256];
static float ratios[]={-1,4,3,2,1.8,1.5,1.3,1,.75};
static const uintptr_t base=0x140000000,box=0x30000000,object=0x10000000;
static int32_t field(int off){int32_t v;memcpy(&v,testbox+off,4);return v;}
static void put(int off,int32_t val){memcpy(testbox+off,&val,4);}
static void out(Txt s){printf("%.*s\n",(int)s.len,s.data);}
static void logfn(uintptr_t ctx,pengvin_log_level_t level,Txt s){out(s);}
static bool compare;
static int messages;
static void toast(uintptr_t ctx,Txt s,uint32_t d){
    assert(compare && "unexpected popup");
    messages++;out(s);
}
static uint32_t action(uintptr_t ctx,const pengvin_action_desc_t *d){
    if(d->default_key.vk==0xbc){downshift=d->callback;return 3;}
    if(d->default_key.vk==0xbe){upshift=d->callback;return 4;}
    if(d->default_key.vk==0x77){assert(d->default_key.modifiers==1 && d->consume && d->user==token);airport=d->callback;return 2;}
    assert(d->default_key.vk==0x75);toggle=d->callback;token=d->user;return 1;
}
static uint32_t choices[40],first_choice;
static uint32_t choice(uintptr_t c,Txt k,Txt l,Txt d,const Txt *names,size_t count,uint32_t def,pengvin_config_choice_fn f,uintptr_t u){
    assert(def<count && count>=3 && names);
    if(!first_choice)first_choice=next+1;
    choices[++next]=def;return next;
}
static uint32_t gc(uintptr_t c,uint32_t i){assert(i>=first_choice && i<first_choice+11);return choices[i];}
static bool sc(uintptr_t c,uint32_t i,uint32_t v){choices[i]=v;return true;}
static uint32_t rb(uintptr_t c,Txt k,Txt l,Txt d,bool b,pengvin_config_bool_fn f,uintptr_t u){
    if(k.len==13 && !memcmp(k.data,"vanilla_share",13)){share_id=next+1;assert(b);}
    if(k.len==15 && !memcmp(k.data,"custom_controls",15)){custom_id=next+1;assert(b);}
    if(k.len==strlen("holster_on_entry") && !memcmp(k.data,"holster_on_entry",k.len))holster_id=next+1;
    if(k.len==10 && !memcmp(k.data,"racing_hud",10)){assert(b);race_id=next+1;}
    if(k.len==3 && !memcmp(k.data,"mph",3)){assert(b);mph_id=next+1;}
    if(k.len==strlen("auto_return_speed") && !memcmp(k.data,"auto_return_speed",k.len)){assert(b);auto_return_id=next+1;}
    if(k.len==3 && !memcmp(k.data,"hud",3))hud_id=next+1;
    assert(k.len!=strlen("legacy_lights") || memcmp(k.data,"legacy_lights",k.len));
    assert(k.len!=4 || memcmp(k.data,"swap",4));
    if(k.len==strlen("manual") && !memcmp(k.data,"manual",k.len))manual_id=next+1;
    flags[++next]=b;return next;
}
static uint32_t steering_id;
static int64_t sensitivity=10;
static uint32_t ri(uintptr_t c,Txt k,Txt l,Txt d,int64_t b,int64_t i,int64_t a,int64_t t,pengvin_config_int_fn f,uintptr_t u){
    if(k.len==7 && !memcmp(k.data,"hold_ms",7))assert(b==250);
    if(k.len==11 && !memcmp(k.data,"sensitivity",11)){steering_id=next+1;assert(b==4&&i==1&&a==10);}
    if(k.len==strlen("reverse_camera_lag") && !memcmp(k.data,"reverse_camera_lag",k.len)){
        assert(b==6 && i==1 && a==10 && t==1);reverse_id=next+1;
    }
    if(k.len==strlen("camera_lag") && !memcmp(k.data,"camera_lag",k.len)){
        assert(b==3 && i==0 && a==10 && t==1);cam_id=next+1;
    }
    if(k.len==strlen("camera_return_speed") && !memcmp(k.data,"camera_return_speed",k.len)){
        assert(b==4 && i==1 && a==10 && t==1);return_id=next+1;return_speed=b;
    }
    assert(k.len!=strlen("mode_window_ms") || memcmp(k.data,"mode_window_ms",k.len));
    assert(k.len!=strlen("blink_half_ms") || memcmp(k.data,"blink_half_ms",k.len));
    return ++next;
}
static uint32_t rf(uintptr_t c,Txt k,Txt l,Txt d,double b,double i,double a,double t,pengvin_config_float_fn f,uintptr_t u){return ++next;}
static bool gb(uintptr_t c,uint32_t i){return flags[i];}
static bool sb(uintptr_t c,uint32_t i,bool b){if(i==manual_id)mode_changes++;flags[i]=b;return true;}
static int64_t gi(uintptr_t c,uint32_t i){return i==steering_id?sensitivity:i==cam_id?cam_lag:i==reverse_id?reverse_lag:i==return_id?return_speed:250;}
static double scale_value=1.;
static double gf(uintptr_t c,uint32_t i){return scale_value;}
static bool yes(void){return true;}
static uint32_t extra_buttons;
static uint8_t vendor=PENGVIN_PAD_VENDOR_XBOX;
static uint8_t pad_vendor(uint32_t slot){assert(!slot);return vendor;}
static uint32_t extras(uintptr_t ctx,uint32_t slot){assert(!slot);return extra_buttons;}
static bool key(uint8_t k){return (k==0x57&&keyboard)||(k==0x53&&key_s);}
static uint32_t mb(uintptr_t c){return mouse;}
static int phone_mode;
static bool phone(uintptr_t c,pengvin_phone_state_t *p){
    p->flags=phone_mode==1?(PENGVIN_PHONE_STATE_HOME|PENGVIN_PHONE_STATE_FREE):(phone_mode==6 || phone_mode==7)?PENGVIN_PHONE_STATE_HOME:0;
    p->open=phone_mode==2?7:0;
    return true;
}
static uint32_t bits(float f){uint32_t v;memcpy(&v,&f,4);return v;}
static bool scripted,fade_in;
static bool native(uint64_t hash,const uint64_t *a,size_t n,uint64_t *r,size_t count){
    switch(hash){
    case 0xBC4DDF7E6F240053ULL:assert(n==2);*r=bits(0.91f);break;
    case 0x9D3825FF88C2ACF0ULL:assert(n==4);*(uint64_t*)a[2]=bits(60.f);*(uint64_t*)a[3]=bits(30.f);break;
    case 0xE391F2AC5DB3E2CBULL:
        assert(n==3 && !a[0] && !a[1] && a[2]==1);cam_queries++;*r=hash==blocked_cam;break;
    case 0xCE552407408387F8ULL:case 0x46F61F889670BA90ULL:case 0x02FB2A5D701F2DB0ULL:
        assert(!n);*r=hash==blocked_cam;break;
    case 0x95BE623A0D24F67EULL:
        assert(count==2 && n==3 && a[0]==1 && a[1]==2 && a[2]==1);
        r[0]=(uint64_t)bits(forward_speed)<<32;r[1]=0;break;
    case 0xBE0F39BFDF49C015ULL:assert(!n);*r=0;break;
    case 0xBF3072E0CFFAE89EULL:assert(n==1&&!a[0]);*r=0; // Global control flag stays false even on the road.
        break;
    case 0xE78CFDF3E21262AFULL:assert(n==2&&a[0]==1);*r=scripted;break;
    case 0x005D10DBF313339CULL:assert(!n);*r=fade_in;break;
    case 0x20D007B80AB8D37FULL:assert(!n);*r=faded;break;
    case 0x184772FFFD0C6410ULL:assert(!n);*r=0;break;
    case 0xA89B909E4BE89767ULL:assert(n==2&&a[0]==1);*r=interior?77:0;break;
    case 0xA848BFF0F7C2B682ULL:assert(n==2&&a[0]==1&&a[1]==2);*r=frozen;break;
    case 0x3F87DCBC45A6BB22ULL:assert(!n);*r=prompt?0x11:0;break;
    case 0xD33613CFE552CF8AULL:assert(n==2&&a[0]==1);*r=engine;break;
    case 0xA44F6468DBED263FULL:assert(compare && n==2 && count==2);r[0]=(uint64_t)bits(1)<<32;r[1]=0;break;
    case 0x13D4BE90ACAD1FDAULL:assert(compare && !n && count==2);r[0]=(uint64_t)bits(-3)<<32|bits(4);r[1]=bits(1.7f);break;
    case 0xE1AF7095FB508868ULL:assert(compare && !n);*r=bits(55);break;
    case 0x6C660BB25792A0F9ULL:{assert(n==3&&a[2]==1);float x=a[0]==42?player_x:0;r[0]=bits(x);r[1]=0;break;}
    case 0x098A5D55219FEBD4ULL:assert(n==3&&a[2]==5);*r=trunk_open?0x3f800000:0;break;
    case 0x5B98DBEDAAF31C6DULL:assert(n==5&&a[2]==5&&!a[3]&&!a[4]);trunk_open=true;break;
    case 0xE02F15F695C3DB46ULL:assert(n==4&&a[2]==5&&!a[3]);trunk_open=false;break;
    case 0x3465D18749B305EBULL:assert(n==5&&a[0]==1&&!a[3]&&!a[4]);engine=a[2];break;
    case 0x32F80E5ECB9E97D7ULL:assert(n==2&&a[0]==42);*r=shooting;break;
    case 0xA8FED2547BDA3A0FULL:assert(n==2&&a[0]==42);*r=held_only?held_only:weapon;break;
    case 0x272EFAD142263DCAULL:assert(n==2&&a[0]==42);*r=holstered;break;
    case 0x650F4A03C4C6F56CULL:
        assert(n==3&&a[0]==42&&a[1]==7&&!a[2]&&count==2);
        r[0]=weapon_object?33:0;r[1]=weapon_object?2:0;break;
    case 0x045C4FA1175DA798ULL:
        assert(n==3&&!a[0]&&a[1]==0xb238fe0b&&a[2]==bits(1.f)&&weapon_object);
        taps++;weapon=0x5595784F;weapon_object=false;*r=1;break;

    case 0x720E1FEEB8C2F549ULL: *r=pause_game;break;
    case 0x6471F11FF69D8A77ULL: r[0]=42;r[1]=7;break;
    case 0x124601077D955A79ULL:*r=!on_foot;break;
    case 0xB7CB1BED799F158EULL:*r=1;break;
    case 0xD1F0E9882BD42914ULL:assert(n==2 && (a[0]==1||a[0]==33) && a[1]==2);*r=1;break;
    case 0x465FE2ABC5781BB4ULL:
        assert(!passenger && !on_foot && n==5 && a[0]==42 && a[1]==7 && !(a[2]&15) && !a[3] && !a[4]);
        weapon_queries++;memcpy((void*)(uintptr_t)a[2],&weapon,sizeof(weapon));*r=1;break;
    case 0x12D191DEF700EF66ULL:assert(n==2 && a[0]==42 && a[1]==7);*r=0x5595784F;break;
    case 0xAB6883F352096D4DULL:
        assert(!passenger && !on_foot && n==8 && a[0]==42 && a[1]==7 && a[2]==0x5595784F);
        assert(a[3]==1 && !a[4] && !a[5] && !a[6] && !a[7]);
        holsters++;if(!ignore_selection){weapon=a[2];weapon_object=false;}break;
    case 0x7030AF245D52AA90ULL:*r=phone_mode==3 || phone_mode==6;break;
    case 0x7D0DA88AD501AD08ULL:assert(n==3 && a[0]==42 && a[2]<=1);*r=phone_mode==4+(int)a[2];break;
    case 0xE5D157829F6B52FEULL:r[0]=1;r[1]=2;break;
    case 0x8F49AC9944BF22DDULL:r[0]=passenger?43:42;r[1]=7;break;
    case 0x6DEF2C9A2589560CULL:*r=motorcycle?0xBBE573F0B7DA49A8ULL:0x321B763D05866BADULL;break;
    case 0x5ACC207E04945AEFULL:*r=bits(speed);break;
    case 0x4D649D5A69C1BD17ULL:assert(n==3);*r=flash;break;
    case 0x582C0998B0981713ULL:assert(!n);*r=game_time;break;
    case 0x67AB7A0838693A63ULL:*r=a[2]==0xc6a2c4f2?low:a[2]==0xe3a0bac9?high:turn[a[2]==0xe91d4563];break;
    case 0x869C1F4818C690F1ULL:
        assert(n==2 && a[0]==1 && a[1]==2 && count==1);
        *r=selector;break;
    case 0x4F5D183C846CFE99ULL:
        assert(n==5 && a[0]==1 && a[1]==2 && (a[2]==1||a[2]==2) && !a[3] && !a[4]);
        mode_writes++;selector=a[2];low=selector==2;break;
    case 0x9408EC238C9C66B2ULL:
        assert(n==3 && a[0]==1 && a[1]==2 && a[2]<=1);
        beam_writes++;high=a[2];break;
    case 0x1561A233A564614AULL:
        assert(n==4 && a[2]<=1 && a[3]<=1);
        // Simulate a vehicle which ignores the old per-side switch.
        break;
    case 0x322DBCF7D628E999ULL:case 0xE4DD7ADCA161102BULL:{
        assert(n==6 && a[0]==1 && a[1]==2 && a[3]<=1 && !a[4] && !a[5]);
        if(a[2]==0x6ad8e078){
            reverse_lit=hash==0x322DBCF7D628E999ULL;
            assert(a[3]==reverse_lit);
            break;
        }
        assert(a[2]==0xe91d4563 || a[2]==0xf9c8d7fc);
        int side=a[2]==0xe91d4563;
        overridden[side]=hash==0x322DBCF7D628E999ULL;
        turn[side]=a[3];break;
    }
    default:assert(0);
    }
    return true;
}
// The plate setup match, the lookup call in it and one render object.
static const uintptr_t setup=0x141000000,record=0x60000000;
static int phone_prompts;
static bool read_mock(uintptr_t a,uint8_t *o,size_t n){
    if(a==base+0x7bc5dd8 && n==8){
        if(!phone_prompts)return false;
        uint64_t header=0x200000000ULL;memcpy(o,&header,8);return true;
    }
    if(a==0x200000000ULL && n==16){
        uint64_t header[]={0x200001000ULL,0x200000058ULL};memcpy(o,header,n);return true;
    }
    if(a==0x200001000ULL && n==2*0x58){
        uint32_t rows[2][22]={{0}};
        rows[0][2]=0xed3bb0ff;rows[1][2]=0x085e9ac1;
        for(int i=0;i<phone_prompts;i++){rows[i][14]=2;rows[i][19]=1;}
        memcpy(o,rows,n);return true;
    }
    const uint8_t tail[]={0x48,0x89,0xcb,0xe8};
    const uint64_t owner=object;
    if(a==setup+0x4b&&n==4){memcpy(o,tail,n);return true;}
    if(a==setup+0x8d&&n==1){*o=0xe8;return true;}
    if(a==setup+0x8e&&n==4){memset(o,0,n);return true;}
    if(a==record+8&&n==8){memcpy(o,&owner,n);return true;}
    if(a==record+0x508&&n==8){memcpy(o,"AH3  76Y",n);return true;}
    uint8_t obj[16]={0x56,0x48,0x83,0xec,0x20,0xe8,0x76,0x22,0x70,0xff,0x48,0x85,0xc0,0x74,0x1e,0x48};
    uint8_t trans[16]={0x89,0xc8,0x25,0,0,0x3e,0,0x3d,0,0,4,0,0x75,0x3a,0x81,0xe1};
    uint8_t pedal[16]={0x48,0x83,0xec,0x38,0x8b,0x44,0x24,0x60,0x4d,0x8b,0x10,0x4c,0x8d,0x44,0x24,0x30};
    const uint8_t getter[]={0x48,0x8b,5,0xd1,0xb0,0x98,4,0xc3};
    const uint8_t finish[]={0x48,0x83,0xec,0x28,0xc4,0xe2,0x79,0x18,0x0d};
    const uint8_t site[]={0xc5,0xfa,0x10,0x86,0x70,0x49,0,0};
    if(a==base+0xd35050 && n==16)memcpy(o,obj,n);
    else if((a==base+0x5056860 || a==base+0x4ec2d10) && n==16)memcpy(o,trans,n);
    else if(a==base+0x5299a50 && n==16)memcpy(o,pedal,n);
    else if(a==object+0x9c && n==4)memcpy(o,&entity_id,n);
    else if(a==base+0x5073c10&&n==sizeof(getter))memcpy(o,getter,n);
    else if(a==base+0xfbcf70&&n==sizeof(finish))memcpy(o,finish,n);
    else if((a==base+0xfbcead||a==base+0x322314b)&&n==sizeof(site))memcpy(o,site,n);
    else if(a==base+0x99fece8&&n==8)memcpy(o,&director,n);
    else if(a==director+0x238&&n==8)memcpy(o,&active_cam,n);
    else if(a==object+0x40&&n==64)memcpy(o,body_pose,n);
    else if(a==active_cam+0x20&&n==64)memcpy(o,cam_pose,n);
    else if(a>=box&&a+n<=box+256)memcpy(o,testbox+(a-box),n);
    else if(a==0x20000028&&n==4)memcpy(o,&engine_rad_s,n);
    else if(a>=0x50000000&&a+n<=0x50000000+sizeof(ratios))memcpy(o,(uint8_t*)ratios+(a-0x50000000),n);
    else assert(0);
    return true;
}
static bool known(uintptr_t p,size_t n){return (p==box&&n<=256)||(p==0x40000000&&n==8);}
static bool write_mock(uintptr_t a,const uint8_t*d,size_t n){
    if(a==active_cam+0x20&&n==64){memcpy(cam_pose,d,n);cam_writes++;return true;}
    assert((a==box+0xd8 && n==8)||(a==box+0x50 && n==4));memcpy(testbox+(a-box),d,n);return true;
}
static bool lookup(uintptr_t f,const uint64_t*a,size_t n,uint64_t*out,uint32_t*err){
    if(f==base+0x5299a50){
        assert(n==5 && a[0]==0x40000000 && a[3]==1 && a[4]==55);
        const float *pair=(const float*)a[2];
        assert(pair[1]==0.f && pair[0]>=-1.f && pair[0]<=1.f);
        if(a[1]==0xEA0151DC00000000ULL){gas=pair[0];gas_calls++;}
        else{assert(a[1]==0x0E83633C00000000ULL && pair[0]>=0.f);brake=pair[0];brake_calls++;}
        *out=1;return true;
    }
    assert(n==1);
    if(f==setup+0x92){assert(a[0]==0x40003);*out=record;return true;}
    if(f==base+0x4ec2d10){assert(a[0]==0x40003);*out=0x40000000;return true;}
    if(f==base+0xd35050){assert(*(const uint64_t*)a[0]==1);*out=object;}
    else{assert(f==base+0x5056860&&a[0]==0x40003);*out=box-16;}
    return true;
}
static bool stage(uintptr_t c,uintptr_t p,const uint8_t *sig,size_t n,pengvin_hook_callback_fn before,pengvin_hook_callback_fn after,uintptr_t u,const uint64_t *gate){
    assert(p==base+0x5199c60 && n==8);pre=before;post=after;user=u;return true;
}
static void tick(void){mod.tick(mod.user,1,1./60.,true);}
static uint32_t pad(uint32_t b,float rt){
    pengvin_pad_t p={.buttons=b,.right_trigger=rt};
    uint32_t mask=mod.on_gamepad(mod.user,0,true,&p);
    return p.buttons&~mask;
}
static void tap_light(uint32_t key){
    assert(!pad(key,0));assert(!pad(0,0));tick();
    assert(!pad(0,0)); // No simulated X, even when automatic.
}
static void direct_lights(void){
    tap_light(PENGVIN_PAD_DPAD_RIGHT);
    assert(!mode_writes && !beam_writes);
    tap_light(PENGVIN_PAD_DPAD_LEFT);
    assert(selector==2 && low && !high && mode_writes==1 && beam_writes==0);
    for(int i=1;i<=5;i++){
        tap_light(PENGVIN_PAD_DPAD_RIGHT);
        assert(low && high==(i%2) && mode_writes==1 && beam_writes==i);
    }
    assert(!flags[manual_id]);
    for(int i=0;i<2;i++){
        assert(!pad(PENGVIN_PAD_X,0));
        tick();
        assert(pad(0,0)==PENGVIN_PAD_LEFT_SHOULDER);
        usleep(85000);tick();
        assert(!pad(0,0) && low && high && mode_writes==1 && beam_writes==5);
    }
    puts("PASS: two automatic X taps send two short LB actions and keep high beams on.");
    for(int i=0;i<5;i++){
        usleep(80000);tick();assert(!pad(0,0));
        assert(low && high && mode_writes==1 && beam_writes==5);
    }
    tap_light(PENGVIN_PAD_DPAD_LEFT);
    assert(!low && !high && selector==1 && mode_writes==2 && beam_writes==6);
    // Car already lit automatically: synchronize the selector once.
    usleep(95000);selector=0;low=true;
    tap_light(PENGVIN_PAD_DPAD_RIGHT);
    assert(low && high && selector==2 && mode_writes==3 && beam_writes==7);
    // External lights-off must not cause another attempt.
    high=low=false;
    for(int i=0;i<5;i++){
        usleep(80000);tick();assert(!pad(0,0));
        assert(!low && !high && mode_writes==3 && beam_writes==7);
    }
}
static void pedals(float lt,float rt){
    pengvin_pad_t p={.left_trigger=lt,.right_trigger=rt};
    mod.on_gamepad(mod.user,0,true,&p);
}
static void update(int hi,int lo){
    const int top=field(0xd8),bottom=field(0xdc);
    pengvin_regs_t r={.rcx=box,.rsp=0x20000000};
    r.xmm[2][0]=bits(100.f);
    r.xmm[3][0]=bits(700.0f);
    pre(user,&r);
    assert(field(0x50)==1); // previous physical drive state restored
    if(field(0xd8)!=hi || field(0xdc)!=lo)fprintf(stderr,"phone %d expected %d/%d got %d/%d\n",phone_mode,hi,lo,field(0xd8),field(0xdc));
    assert(field(0xd8)==hi && field(0xdc)==lo);
    post(user,&r);
    assert(field(0xd8)==top && field(0xdc)==bottom);
}
// D-pad Down + A belongs to GTA. F6 alone switches M/A here.
static void mode_switching(void) {
    const uint32_t both=PENGVIN_PAD_DPAD_DOWN|PENGVIN_PAD_A;
    assert(manual_id && !flags[manual_id]);
    assert(pad(both,0)==both);assert(pad(0,0)==0);tick();
    assert(!flags[manual_id] && !mode_changes);
    for(int i=0;i<4;i++){
        toggle(token,1);tick();update(i%2?8:6,i%2?0:6);
        assert(flags[manual_id]==!(i%2) && mode_changes==(uint32_t)i+1);
    }
    assert(!mode_writes && !beam_writes);
    for(int i=0;i<3;i++){usleep(70000);tick();update(8,0);}
}
static bool drew_speed,drew_gear,drew_mode,drew_dial,drew_bar,arrow[2];
static bool find_id(int id);
static int segments,blue_count,status_count,lamp_state;
static bool racing_gauges[3];
static int trip_suffix;
static FILE *capture;
static int meshes,conditions_seen;
static void mesh(uintptr_t ctx,uint32_t canvas,const pengvin_mesh_vertex_t *v,size_t n,const uint32_t *idx,size_t m){
    assert(!canvas && n>=12 && !(n%4) && m==(n/4-1)*18);
    for(size_t i=0;i<m;i++)assert(idx[i]<n);
    for(size_t i=0;i<n;i++)assert(v[i].x>=668 && v[i].x<=3172 && v[i].y>=1500 && v[i].y<=2160);
    meshes++;
    if(capture){
        fprintf(capture,"ring %f %f %f %f",v[5].r,v[5].g,v[5].b,v[5].a);
        for(size_t i=4;i<n-4;i+=4)fprintf(capture," %f %f",(v[i].x+v[i+1].x)/2,(v[i].y+v[i+1].y)/2);
        for(size_t i=n-8;i>=4;i-=4)fprintf(capture," %f %f",(v[i+2].x+v[i+3].x)/2,(v[i+2].y+v[i+3].y)/2);
        fprintf(capture,"\n");
    }
}
static int unit_sprite, displayed_speed, place;
static int glyph,badge;
static float gear_alpha;
static int classic_distance_unit;
static const uint64_t hudkey=0x5653484602020000ULL;
static void shape(uintptr_t ctx,float x,float y,float a,float b,float c,float d,float e,float f,float g){
    if(capture)fprintf(capture,"rect %f %f %f %f %f %f %f %f %f\n",x,y,a,b,c,d,e,f,g);
    if(flags[race_id] && b==24 && a>6 && a<7){
        segments++;if(e==1 && c<.2f)blue_count++;
    }
    if(x==700.f && y==1960.f && a==484.f && b==22.f)drew_bar=true;
}
static void stroke(uintptr_t ctx,float x,float y,float a,float b,float c,float d,float e,float f,float g){
    if(capture)fprintf(capture,"line %f %f %f %f %f %f %f %f %f\n",x,y,a,b,c,d,e,f,g);
}
static void circle(uintptr_t ctx,float x,float y,float rad,float r,float g,float b,float a,float thick){
    if(!flags[race_id] && capture)fprintf(capture,"dot %f %f %f %f %f %f %f\n",x,y,rad,r,g,b,a);
    if(flags[race_id]){
        if(capture)fprintf(capture,"dot %f %f %f %f %f %f %f\n",x,y,rad,r,g,b,a);
        return;
    }
    assert(x-rad>=700 && y-rad>=1796 && y+rad<=2106);
    if(rad==76.f && x==776.f && y==1872.f)drew_dial=true;
}
static uint64_t loaded[4096];
static int loads;
static int find(uint64_t key){
    for(int i=0;i<loads;i++)if(loaded[i]==key)return i;
    return -1;
}
static int sprite_id(uint64_t key){
    assert(key>>48==0x5653);
    int id=(int)(key>>32&0xffff);assert(id<162);return id;
}
static uint32_t be(const uint8_t*p){return (uint32_t)p[0]<<24|p[1]<<16|p[2]<<8|p[3];}
static int32_t load(uintptr_t ctx,uint64_t key,const uint8_t*p,size_t n,uint32_t*w,uint32_t*h) {
    assert(n>32 && !memcmp(p,"\x89PNG",4));
    *w=be(p+16);*h=be(p+20);
    assert(*w==(key>>16&0xffff) && *h==(key&0xffff));
    sprite_id(key);
    if(find(key)<0){assert(loads<4096);loaded[loads++]=key;}
    return 1;
}
static bool find_id(int id){
    for(int i=0;i<loads;i++)if(sprite_id(loaded[i])==id)return true;
    return false;
}
static int32_t release(uintptr_t ctx,uint64_t key){
    int i=find(key);
    if(i<0)return 0;
    loaded[i]=loaded[--loads];return 1;
}
static int32_t draw(uintptr_t ctx,uint64_t sized,float x,float y,float w,float h,float r,float g,float b,float a,int32_t add){
    if(find(sized)<0)return 0;
    assert(w==(float)(sized>>16&0xffff) && h==(float)(sized&0xffff));
    uint64_t key=hudkey+sprite_id(sized);
    if(key==hudkey+37 || key==hudkey+38){
        assert(g>.65f && r<.4f);
        conditions_seen|=1<<(key-hudkey-37+(flags[race_id]?2:0));
    }
    if(flags[race_id]){
        assert(key>=hudkey && key<hudkey+162 && x>=668 && y>=1500 && x+w<=3172 && y+h<=2160);
        int i=key-hudkey;
        if(i==112 || i==113)badge=i-100;
        if(i>=34 && i<=36){
            assert(r==g && g==b && r>.8f && a>.20f && a<.30f);
            status_count++;
            if(i==36)lamp_state=0;else arrow[i-34]=false;
        }
        if(i>=19 && i<=22){
            assert(a==1.f && (i==22 ? b==1.f : g==1.f));
            assert(x>1690 && x+w<2150 && y>1890 && y+h<2050);
            status_count++;
            if(i<=20)arrow[i-19]=g>.9f;
            else lamp_state=(i==22 && b==1.f)?2:(g>.9f?1:0);
        }
        if(i>=122 && i<=124)racing_gauges[i-122]=true;
        if((i==139 || i==140) && r>0)trip_suffix=i;
        if(capture)fprintf(capture,"image %d %f %f %f %f %f %f %f %f\n",i,x,y,w,h,r,g,b,a);
        return 1;
    }
    assert(key>=hudkey && key<hudkey+162 && x>=698 && y>=1796 && x+w<=1184 && y+h<=2106 && !add);
    int id=(int)(key-hudkey);
    if(capture)fprintf(capture,"image %d %f %f %f %f %f %f %f %f\n",id,x,y,w,h,r,g,b,a);
    if(id==12 || id==13)badge=id;
    if(id==15)assert(x==846 && x+w==918);
    if(id==39 || id==40){
        assert(r<.5f && g>.8f && b>.75f && a==1.f);
        assert(x==1120 && x+w<=1146 && h>=20);
        classic_distance_unit=id;
    }
    if(id==9 && h==92.f)drew_speed=true;
    if(id==14 || id==33){assert(w==90.f && h==42.f);unit_sprite=id;}
    if(place && id<10 && (h==92.f || h==70.f)){
        displayed_speed+=place*id;place*=10;
    }
    if(h==100.f) {
        assert(x>730 && x+w<820 && y==1822.f);
        glyph=id;gear_alpha=a;if(id==7)drew_gear=true;
    }
    if(h==92.f || h==70.f)assert(x>=864.f && x+w<=1087.f);
    if(id==12 && h==22.f)drew_mode=true;
    if(id>=19 && id<=22) assert(y+h/2==2070.f && x>=920 && x+w<=1128);
    if(id==19||id==20)arrow[id-19]=g>.9f;
    return 1;
}
static pengvin_overlay_t hud;
static void expect_speed(bool mph,int value){
    flags[mph_id]=mph;
    place=1;displayed_speed=0;unit_sprite=-1;
    tick();mod.overlay(mod.user,&hud);
    assert(unit_sprite==(mph?33:14) && displayed_speed==value && place>1);
    place=0;
}
static void expect_turn(bool left,bool right) {
    arrow[0]=!left;arrow[1]=!right;
    tick();mod.overlay(mod.user,&hud);
    assert(arrow[0]==left && arrow[1]==right);
}
static void check_signals(void) {
    game_time=12;turn[1]=true;flash=true;expect_turn(true,false);
    game_time=280;flash=false;expect_turn(false,false);
    game_time=484;flash=true;expect_turn(true,false);
    game_time=500;turn[1]=false;turn[0]=true;expect_turn(false,true);
    game_time=900;expect_turn(false,false);
    game_time=1300;expect_turn(false,true);
    game_time=1400;turn[1]=true;expect_turn(true,true);
    game_time=1800;expect_turn(false,false);
    game_time=2200;expect_turn(true,true);
    turn[1]=turn[0]=false;expect_turn(false,false);
}
static void signal_changes(void){
    // One physical tap. Simulate GTA cancelling the old side on the first press.
    for(int left=0;left<2;left++){
        flags[hud_id]=left;
        flash=false;
        turn[!left]=true;
        tick();
        uint32_t key=left?PENGVIN_PAD_LEFT_SHOULDER:PENGVIN_PAD_RIGHT_SHOULDER;
        uint32_t dir=left?PENGVIN_PAD_DPAD_LEFT:PENGVIN_PAD_DPAD_RIGHT;
        assert(!pad(key,0));assert(pad(0,0)==dir);
        turn[!left]=false;
        tick();usleep(80000);assert(!pad(0,0));
        usleep(40000);tick();assert(pad(0,0)==dir);
        turn[left]=true;
        tick();usleep(80000);assert(!pad(0,0));
        // A second tap on the same side must only switch off.
        assert(!pad(key,0));assert(pad(0,0)==dir);
        turn[left]=false;
        tick();usleep(80000);assert(!pad(0,0));
        usleep(40000);tick();assert(!pad(0,0));
    }
    flags[hud_id]=true;flash=true;
    puts("PASS: one-tap left/right changes between flashes, HUD on/off, same-side cancel.");
}
static void shoulder_hold(void){
    uint32_t both=PENGVIN_PAD_LEFT_SHOULDER|PENGVIN_PAD_RIGHT_SHOULDER;
    assert(!pad(both,0));
    for(int i=0;i<5;i++){
        usleep(70000);assert(!pad(both,0));tick();update(8,0);
    }
    assert(!pad(0,0));tick();
}
static void hazards(void){
    game_time=3000;
    shoulder_hold();
    assert(overridden[0] && overridden[1] && turn[0] && turn[1]);
    for(int i=0;i<8;i++){
        game_time=3000+i*400;
        expect_turn(i%2==0,i%2==0);
        assert(turn[0]==(i%2==0) && turn[1]==turn[0]);
    }
    assert(hud_id && flags[hud_id]);
    flags[hud_id]=false;game_time=6200;tick();assert(turn[0] && turn[1]);
    game_time=6600;tick();assert(!turn[0] && !turn[1]);
    flags[hud_id]=true;shoulder_hold();assert(!overridden[0] && !overridden[1]);
    for(int left=0;left<2;left++){
        shoulder_hold();assert(turn[0] && turn[1]);
        if(left){game_time+=400;tick();assert(!turn[0] && !turn[1]);}
        assert(!pad(left?PENGVIN_PAD_LEFT_SHOULDER:PENGVIN_PAD_RIGHT_SHOULDER,0));
        assert(!pad(0,0));
        tick();assert(!overridden[0] && !overridden[1] && !turn[0] && !turn[1]);
        usleep(85000);tick();assert(!pad(0,0));
        usleep(45000);tick();assert(!pad(0,0));
    }
    puts("PASS: either shoulder cancels hazards without a directional pulse in either phase.");
}
static void seat_transitions(void){
    assert(holster_id && flags[holster_id] && holsters==1 && weapon_queries>=1);
    weapon=0x362C337E;mouse=2;tick();mouse=0;
    pause_game=true;tick();pause_game=false;tick();
    assert(weapon==0x362C337E && holsters==1 && weapon_queries>=1);
    shoulder_hold();assert(overridden[0] && overridden[1]);
    on_foot=true;tick();assert(!overridden[0] && !overridden[1]);
    keyboard=true;on_foot=false;tick();tick();keyboard=false;
    assert(holsters==2 && weapon==0x5595784F);
    uint32_t before=weapon_queries;on_foot=true;tick();on_foot=false;tick();assert(holsters==2 && weapon_queries==before+1);
    weapon=0x362C337E;passenger=true;tick();assert(weapon_queries==before+1);
    flags[holster_id]=false;passenger=false;tick();flags[holster_id]=true;tick();
    assert(weapon_queries==before+1 && holsters==2 && weapon==0x362C337E);
}
static void expected_gear(int id){
    glyph=-1;tick();mod.overlay(mod.user,&hud);
    if(glyph!=id || gear_alpha<1.f){
        // The outgoing glyph stays on screen for 50 ms, then the new
        // one takes another 70 ms to reach full opacity.
        // Keep script updates inside the 48 ms pedal routing window.
        for(int i=0;i<5;i++){usleep(25000);tick();}
        glyph=-1;mod.overlay(mod.user,&hud);
    }
    assert(glyph==id && gear_alpha==1.f);
}
static bool brake_onset(void) {
    speed=0.f;put(0xc4,1);pad(0,0);tick();update(8,0);
    toggle(token,1);tick();update(1,1);
    for(int i=0;i<3;i++){
        // Inspect what reaches the native LT/reverse binding before the
        // next script call can send a service-brake command.
        int before=brake_calls;
        pengvin_pad_t p={.left_trigger=.72f};
        mod.on_gamepad(mod.user,0,true,&p);
        if(p.left_trigger!=0.f){
            fprintf(stderr,"Stock LT before first brake packet: %.2f\n",p.left_trigger);
            return false;
        }
        if(i==1)pedals(0,0); // press and release between two script ticks
        tick();update(1,1);
        assert(brake_calls==before+1 && gas==0.f && brake==.72f && field(0x50)==3);
        pedals(0,0);tick();update(1,1);assert(brake_calls==before+1);
    }
    toggle(token,1);tick();update(8,0);
    pengvin_pad_t stock={.left_trigger=.72f};
    mod.on_gamepad(mod.user,0,true,&stock);
    assert(stock.left_trigger==.72f);
    pad(0,0);return true;
}
static void handbrake_blips(void) {
    // Same physical A, RT and RPM samples for the original and fixed builds.
    // Engine speed is a test input. Verify the driveline output, not physics.
    speed=0.f;put(0xc4,1);pad(0,0);tick();update(8,0);
    toggle(token,1);tick();update(1,1);
    const int initial=gas_calls;
    const float rt[]={.8f,0.f,.85f,.02f,0.f,.9f,0.f,0.f};
    const float rpm[]={5000.f,5000.f,4750.f,4900.f,4680.f,4550.f,4200.f,1000.f};
    for(size_t i=0;i<sizeof(rt)/sizeof(rt[0]);i++){
        engine_rad_s=rpm[i]/9.549297f;
        pengvin_pad_t p={.buttons=PENGVIN_PAD_A,.right_trigger=rt[i]};
        assert(!mod.on_gamepad(mod.user,0,true,&p));
        assert(p.buttons==PENGVIN_PAD_A && p.right_trigger==rt[i]);
        tick();update(1,1);
        assert(gas_calls==initial && brake_calls==initial);
        if(rpm[i]>1100.f && field(0x50)!=1)
            fprintf(stderr,"Unexpected clutch cut with A held, RT=%.2f, RPM=%.0f\n",rt[i],rpm[i]);
        assert(field(0x50)==(rpm[i]>1100.f?1:3));
    }
    // Service brake takes priority with both A and RT held.
    engine_rad_s=5000.f/9.549297f;
    pengvin_pad_t both={.buttons=PENGVIN_PAD_A,.left_trigger=1.f,.right_trigger=1.f};
    mod.on_gamepad(mod.user,0,true,&both);
    tick();update(1,1);assert(field(0x50)==3 && gas==0.f && brake==1.f);
    engine_rad_s=300.f;pad(0,0);toggle(token,1);tick();update(8,0);
}
static void manual_braking(void){
    // Begin in D. Pick each actual gear and switch to M, even if the
    // simulated engine keeps requesting reverse against the locked range.
    for(int g=8;g>=1;--g){
        speed=6.f;put(0xc4,g);pedals(0,0);tick();update(8,0);
        toggle(token,1);tick();update(g,g);
        assert(pad(PENGVIN_PAD_A,.85f)==PENGVIN_PAD_A);
        tick();update(g,g);assert(field(0x50)==1);
        speed=0.f;
        tick();update(g,g);assert(field(0x50)==(g==1?1:3));
        pad(0,.85f);tick();update(g,g);assert(field(0x50)==1);
        pedals(1,0);
        for(int i=0;i<180;i++){
            int before=brake_calls;
            speed=i==0?2.8f:(i==1?3.2f:(i%2?.02f:0.f));
            put(0xc4,i%3?g:0);
            tick();update(g,g);
            assert(brake_calls==before+1 && gas_calls==brake_calls && brake==1.f && gas==0.f);
            assert(field(0x50)==3);
        }
        expected_gear(g);
        pengvin_pad_t braking={.buttons=PENGVIN_PAD_A,.left_trigger=1.f};
        mod.on_gamepad(mod.user,0,true,&braking);
        // At rest the game must not see A, or it drops the brake lights.
        assert(!braking.left_trigger && !braking.buttons);
        tick();update(g,g);assert(brake==1.f && gas==0.f);
        pedals(.38f,.9f);tick();update(g,g);
        assert(gas==.9f && brake==.38f && field(0x50)==1);
        int mixed=gas_calls;
        pedals(1,1);tick();update(g,g);
        for(int i=0;i<10;i++){
            pengvin_pad_t pair={.left_trigger=1.f,.right_trigger=1.f};
            mod.on_gamepad(mod.user,0,true,&pair);
            assert(pair.left_trigger==1.f && pair.right_trigger==1.f);
            tick();update(g,g);
            assert(gas_calls==mixed && brake_calls==mixed && field(0x50)==1);
        }
        pengvin_pad_t stop={.left_trigger=1.f};
        mod.on_gamepad(mod.user,0,true,&stop);
        assert(!stop.left_trigger);
        tick();update(g,g);
        assert(gas_calls==mixed+1 && gas==0.f && brake==1.f && field(0x50)==3);
        if(g==1)break;
        pedals(0,0);tick();update(g,g);assert(field(0x50)==3);
        pedals(0,0.25f);tick();update(g,g);assert(field(0x50)==1);
        // A short X press at rest must only shift on release.
        speed=0.f;
        for(int i=0;i<5;i++){
            pengvin_pad_t held={.buttons=PENGVIN_PAD_X,.left_trigger=1.f};
            mod.on_gamepad(mod.user,0,true,&held);
            assert(!(held.buttons&PENGVIN_PAD_X));
            tick();update(g,g);expected_gear(g);
        }
        pedals(1,0);tick();update(1,1);expected_gear(1);
        pedals(0,0);
        toggle(token,1);tick();update(8,0);
    }
    speed=0;
    // A separate downshift enters R while LT is still held.
    pengvin_pad_t p={.buttons=PENGVIN_PAD_X,.left_trigger=1.f};
    mod.on_gamepad(mod.user,0,true,&p);
    pedals(1,0);tick();update(0,0);assert(field(0x50)==3 && brake==1.f && gas==0.f);
    expected_gear(11);assert(reverse_lit);
    put(0xc4,0);
    p=(pengvin_pad_t){.right_trigger=.82f};
    mod.on_gamepad(mod.user,0,true,&p);
    assert(p.right_trigger==0.f);
    tick();update(0,0);assert(field(0x50)==1 && gas==-.82f && brake==0.f);
    speed=3.f;pedals(.63f,0);tick();update(0,0);
    assert(field(0x50)==3 && brake==.63f && gas==0.f);
    speed=0;tick();update(0,0);expected_gear(11);
    assert(field(0x50)==3 && brake==.63f && reverse_lit);
    pad(PENGVIN_PAD_B,0);pad(0,0);tick();update(1,1);expected_gear(1);
    assert(!reverse_lit);
    put(0xc4,1);
    pedals(0,.4f);tick();update(1,1);assert(field(0x50)==1);
    pedals(.6f,0);tick();update(1,1);assert(field(0x50)==3);
    int before=brake_calls;toggle(token,1);tick();update(8,0);
    assert(field(0x50)==1 && brake_calls==before);
}
static bool cam_stage(uintptr_t ctx,uintptr_t site,uintptr_t target,pengvin_hook_callback_fn before,pengvin_hook_callback_fn after,uintptr_t u,const uint64_t *gate,bool skip) {
    assert(site==base+(sites?0x3223153:0xfbceb5) && target==base+0xfbcf70);
    assert(before && !after && !skip && u && gate && !*gate);
    sites++;camera_before=before;cam_user=u;cam_gate=gate;
    return true;
}
static void render(bool fresh) {
    if(fresh){
        memcpy(cam_pose,body_pose,sizeof(cam_pose));
        cam_pose[12]=16;cam_pose[13]=9;cam_pose[14]=1.7f;
    }
    pengvin_regs_t r={.rsi=0x60000000};
    if(*cam_gate)camera_before(cam_user,&r);
}
static void finish_transition(void){
    // Keep requests fresh through the look grace period and the return
    // from the fixed side angle in render(true).
    for(int i=0;i<12;i++){usleep(95000);tick();if(!flags[manual_id])update(8,0);render(true);}
    tick();
}
static void coast_test(void){
    // Let the native camera trail far to the side while coasting with the
    // wheel turned. Speed jitter or a late gear change must not expose it.
    const float speeds[]={4.f,.6f,.26f,.25f,.24f,.08f,.01f,0.f,-.015f,.005f,0.f};
    assert(!flags[manual_id]);
    for (int manual=0;manual<=1;manual++){
        if(manual)toggle(token,1);
        cam_lag=manual; // locked in D, limited to 4 degrees in M
        for(size_t i=0;i<sizeof(speeds)/sizeof(*speeds);i++){
            forward_speed=speeds[i];speed=__builtin_fabsf(forward_speed);
            pengvin_pad_t steer={.left_x=.75f};
            mod.on_gamepad(mod.user,0,true,&steer);
            tick();update(manual?1:8,manual?1:0);render(true);
            if(!*cam_gate)fprintf(stderr,"Follow lost at %.3f m/s (manual=%d)\n",forward_speed,manual);
            assert(*cam_gate);
            if(!manual)assert(cam_pose[12]==12.f && cam_pose[13]==7.f);
            else assert(cam_pose[12]>=12.f && cam_pose[12]<12.349f);
            assert(cam_pose[14]==1.7f);
        }
        pad(0,0);
        for(int frame=0;frame<240;frame++){
            tick();render(true);assert(*cam_gate && cam_pose[12]<12.35f);
        }
        if(!manual){
            // Auto can show R at rest. Only backing up ends the hold.
            put(0xc4,0);update(8,0);tick();render(true);assert(*cam_gate);
            forward_speed=-.5f;speed=.5f;tick();render(true);assert(*cam_gate && cam_pose[12]==12.f);
            finish_transition();assert(!*cam_gate && cam_pose[12]==16.f);
            speed=forward_speed=0;tick();render(true);assert(!*cam_gate);
            put(0xc4,1);update(8,0);
            speed=forward_speed=4;tick();render(true);assert(*cam_gate && cam_pose[12]>15.99f);
            finish_transition();assert(cam_pose[12]==12.f);
        }
    }
    // Hold the stick while parked. Releasing it alone must not recenter.
    pengvin_pad_t look={.right_x=.8f};
    float prior=cam_pose[12];
    mod.on_gamepad(mod.user,0,true,&look);tick();render(true);
    assert(*cam_gate && __builtin_fabsf(cam_pose[12]-prior)<.001f);
    finish_transition();assert(*cam_gate && __builtin_fabsf(cam_pose[12]-prior)<.001f);
    pad(0,0);tick();finish_transition();assert(*cam_gate && __builtin_fabsf(cam_pose[12]-prior)<.001f);
    // Start a slow turn. The native camera never comes anywhere near center.
    pengvin_pad_t circle={.left_x=.9f};
    mod.on_gamepad(mod.user,0,true,&circle);
    speed=forward_speed=.3f;tick();render(true);assert(*cam_gate && __builtin_fabsf(cam_pose[12]-prior)<.001f);
    float previous=cam_pose[12];
    for(int i=0;i<18;i++){
        usleep(48000);tick();update(1,1);render(true);
        assert(cam_pose[12]<=previous+.001f && previous-cam_pose[12]<1.1f);
        previous=cam_pose[12];
    }
    assert(cam_pose[12]>=12.f && cam_pose[12]<12.35f);
    pad(0,0);
    speed=forward_speed=0;tick();assert(*cam_gate);
    cam_lag=10;tick();assert(!*cam_gate);
    cam_lag=0;tick();assert(!*cam_gate);
    speed=forward_speed=10;toggle(token,1);tick();assert(!flags[manual_id]);
    puts("PASS: steering into standstill, D/M, speed noise, R at rest, backing up, stopped free look, slow turn from a fixed side view, stock.");
}
static void front_view(float x, float y){
    memcpy(cam_pose,body_pose,sizeof(cam_pose));
    cam_pose[0]=cam_pose[5]=-1;
    cam_pose[12]=12.f+x; cam_pose[13]=12.f+y; cam_pose[14]=1.7f;
    render(false);
}
static void reverse_camera_test(void){
    // Leave forward at stock and check the separate reverse option.
    // The camera has not turned on the first frame.
    assert(cam_lag==10 && reverse_lag==10);
    for(int manual=0;manual<2;manual++){
        put(0xc4,1);update(8,0);tick();
        bool m=flags[manual_id];if(m!=manual)toggle(token,1);
        speed=forward_speed=4;reverse_lag=1;
        pad(0,0);tick();update(manual?1:8,manual?1:0);tick();assert(!*cam_gate);
        speed=forward_speed=0;tick();
        if(manual){pad(PENGVIN_PAD_X,0);pad(0,0);tick();update(0,0);put(0xc4,0);}
        else {put(0xc4,0);update(8,0);}
        tick();assert(!*cam_gate);
        speed=4;forward_speed=-4;tick();assert(*cam_gate);
        uint32_t writes=cam_writes;
        render(true);assert(cam_writes==writes);
        front_view(0,5);tick();
        // A simulated one-frame jump from behind to the nose should
        // use the full handoff, up to 600 ms. Check the path and endpoint.
        float prior_y=cam_pose[13];
        for(int i=0;i<20;i++){
            usleep(35000);tick();update(manual?0:8,0);front_view(3,4);
            assert(cam_pose[13]>=prior_y-.002f && cam_pose[13]-prior_y<2.f);
            prior_y=cam_pose[13];
        }
        assert(cam_pose[13]>16.99f && cam_pose[12]>11.82f && cam_pose[12]<12.18f);
        assert(cam_pose[14]==1.7f && *cam_gate);
        speed=forward_speed=0;tick();front_view(-3,4);assert(cam_pose[13]>16.99f);
        if(manual)assert(!mod.on_mouse(mod.user,0,3,0,0));
        else {pengvin_pad_t look={.right_x=.8f};mod.on_gamepad(mod.user,0,true,&look);}
        tick();front_view(3,4);assert(cam_pose[13]>16.99f);
        pad(0,0);
        for(int i=0;i<7;i++){usleep(95000);tick();update(manual?0:8,0);front_view(3,4);}
        assert(*cam_gate && cam_pose[13]>16.99f);
        forward_speed=-3;speed=3;tick();front_view(3,4);assert(cam_pose[13]>16.99f);
        tick();front_view(3,4);
        for(int i=0;i<7;i++){usleep(95000);tick();update(manual?0:8,0);front_view(-3,4);}
        assert(cam_pose[13]>16.99f);
        // After a look, GTA stays fixed at the side throughout a reverse turn.
        // Stock forward must not disable the independent front-view return.
        forward_speed=-5;speed=5;
        pengvin_pad_t look={.right_x=.8f};mod.on_gamepad(mod.user,0,true,&look);
        tick();front_view(-3,4);
        for(int i=0;i<7;i++){usleep(95000);tick();update(manual?0:8,0);front_view(5,0);}
        float held_x=cam_pose[12],held_y=cam_pose[13];
        assert(held_x>15.f);
        pad(0,0);
        for(int i=0;i<24;i++){
            usleep(95000);tick();update(manual?0:8,0);front_view(5,0);
            if(i<7)assert(__builtin_fabsf(cam_pose[12]-held_x)<.001f && __builtin_fabsf(cam_pose[13]-held_y)<.001f);
        }
        assert(*cam_gate && cam_pose[13]>16.99f && __builtin_fabsf(cam_pose[12]-12.f)<.18f);
        reverse_lag=10;tick();assert(!*cam_gate);front_view(3,4);assert(cam_pose[12]==15);
        if(manual){toggle(token,1);tick();update(8,0);}
    }
    speed=forward_speed=10;put(0xc4,1);tick();update(8,0);tick();
    puts("PASS: independent reverse limit in D and M, stock forward, front view, stop, mouse, stick, reacquisition and stock reverse.");
}
static void camera_test(void){
    assert(cam_id && mod.on_mouse && !cam_queries && !cam_writes && sites==2);
    speed=20.f;forward_speed=18.f;cam_lag=0;
    pad(0,0);tick();tick();render(true);
    assert(cam_writes==0 && cam_pose[12]==16.f);
    finish_transition();
    uint32_t writes=cam_writes;
    assert(writes && cam_pose[12]==12.f && cam_pose[13]==7.f && cam_pose[14]==1.7f);
    render(false);assert(cam_writes==writes);
    // Render again with no script tick. A different director or recycled entity never gets written.
    render(true);writes++;assert(cam_writes==writes);
    active_cam++;render(true);active_cam--;entity_id++;render(true);entity_id--;assert(cam_writes==writes);
    cam_lag=1;tick();render(true);
    writes++;assert(cam_writes==writes && cam_pose[12]>12.348f && cam_pose[12]<12.349f);
    cam_lag=10;uint32_t q=cam_queries;tick();render(true);assert(q==cam_queries && !*cam_gate);
    cam_lag=0;
    uint64_t skip[]={0xE391F2AC5DB3E2CBULL,0xCE552407408387F8ULL,0x46F61F889670BA90ULL,0x02FB2A5D701F2DB0ULL};
    for(size_t i=0;i<4;i++){blocked_cam=skip[i];tick();render(true);}
    blocked_cam=0;speed=forward_speed=0;tick();render(true);speed=20;forward_speed=-10;tick();render(true);forward_speed=18;
    assert(cam_writes==writes);
    pengvin_pad_t look={.right_x=.8f};
    assert(!mod.on_gamepad(mod.user,0,true,&look) && look.right_x==.8f);tick();render(true);
    finish_transition();assert(!*cam_gate && cam_writes==writes);
    pad(0,0);tick();render(true);assert(cam_writes==writes);
    finish_transition();assert(*cam_gate && cam_pose[12]==12.f);
    assert(!mod.on_mouse(mod.user,0,2,0,0));tick();render(true);assert(cam_pose[12]==12.f);
    for(int i=0;i<7;i++){
        usleep(95000);assert(!mod.on_mouse(mod.user,0,1,0,0));
        tick();update(8,0);render(true);
    }
    assert(*cam_gate && cam_pose[12]==12.f);
    tick();render(true);assert(*cam_gate && cam_pose[12]==12.f);
    finish_transition();assert(*cam_gate && cam_pose[12]==12.f);
    coast_test();
    render(true);finish_transition();assert(*cam_gate && cam_pose[12]==12.f);
    // A native orbit flipping sides in one frame no longer flips the
    // displayed view. With a fixed car, it should settle toward the middle.
    cam_lag=1;tick();render(true);
    assert(cam_pose[12]>12.348f && cam_pose[12]<12.349f);
    usleep(20000);
    memcpy(cam_pose,body_pose,sizeof(cam_pose));
    cam_pose[12]=8;cam_pose[13]=9;cam_pose[14]=1.7f;
    render(false);
    assert(cam_pose[12]>12.f && cam_pose[12]<12.348f && cam_pose[14]==1.7f);
    puts("PASS: abrupt native orbit reversal eases back to center.");
    speed=forward_speed=15;
    for(int call=3;call<=5;call++){
        phone_mode=call;
        uint32_t before=cam_writes;
        tick();update(8,0);render(true);assert(*cam_gate && cam_writes>before);
    }
    assert(!mod.on_gamepad(mod.user,0,true,&look));tick();finish_transition();assert(*cam_gate && cam_pose[12]<12.35f);
    pad(0,0);tick();finish_transition();assert(*cam_gate);
    puts("PASS: automatic shifting, camera limits and free look during calls.");
    uint32_t last=cam_writes;
    pause_game=true;tick();render(true);pause_game=false;phone_mode=1;tick();render(true);phone_mode=0;
    assert(cam_writes==last);
    cam_lag=10;
    puts("PASS: live camera pose, active camera only, repeated frames, limits, free look, automatic return, first person, aim, reverse, pause, phone, stock.");
}
static void weapon_test(void){
    on_foot=true;tick();on_foot=false;weapon=0x5595784F;game_time=15000;
    tick();uint32_t count=holsters;
    weapon=0x1234;weapon_object=true;ignore_selection=true;game_time+=240;tick();
    assert(holsters==count+1 && weapon==0x1234);
    game_time+=450;tick();assert(taps==1 && weapon==0x5595784F);
    ignore_selection=false;game_time+=450;tick();game_time+=200;tick();
    weapon=0x1234;game_time+=200;tick();assert(weapon==0x1234 && taps==1);
    on_foot=true;tick();on_foot=false;shooting=true;tick();shooting=false;game_time+=500;tick();
    assert(weapon==0x1234);
    on_foot=true;tick();on_foot=false;weapon=0x5595784F;weapon_object=true;tick();
    assert(!weapon_object && holsters==count+2);
    on_foot=true;tick();on_foot=false;held_only=0x4567;holstered=true;tick();
    assert(holsters==count+2);
    holstered=false;blocked_cam=0x46F61F889670BA90ULL;game_time+=230;tick();
    assert(holsters==count+3);held_only=0;blocked_cam=0;
    on_foot=true;tick();on_foot=false;weapon=0x1234;mouse=2;tick();mouse=0;
    game_time+=500;tick();assert(holsters==count+3 && weapon==0x1234);
    game_time+=3000;tick();
    puts("PASS: late weapon, visible object, failed selection, single holster action, deliberate redraw, shooting.");
}
static void check_pedals(float lt,float rt,float left,float right){
    pengvin_pad_t p={.left_trigger=lt,.right_trigger=rt};
    mod.on_gamepad(mod.user,0,true,&p);
    assert(p.left_trigger==left && p.right_trigger==right);
}
static void shift_tap(uint32_t key){
    assert(!pad(key,0));assert(!pad(0,0));tick();
}
static void parked_entry_test(void){
    assert(!flags[manual_id]);
    // Leave the previous car while the keyboard has temporary control.
    keyboard=true;toggle(token,1);tick();
    on_foot=true;keyboard=false;tick();pad(0,0);
    engine=false;speed=forward_speed=0;put(0xc4,1);on_foot=false;
    // No gearbox callbacks at all between entry and selecting R.
    tick();drew_mode=false;glyph=-1;mod.overlay(mod.user,&hud);
    assert(drew_mode && glyph==1);
    shift_tap(PENGVIN_PAD_B);expected_gear(2);
    shift_tap(PENGVIN_PAD_X);expected_gear(1);
    shift_tap(PENGVIN_PAD_X);expected_gear(11);
    for(int i=0;i<5;i++){usleep(60000);expected_gear(11);}
    int start=gas_calls;
    check_pedals(.7f,.8f,0,.8f);tick();update(0,0);
    assert(gas_calls==start && brake==.7f && field(0x50)==3);
    check_pedals(0,.8f,0,.8f);tick();update(0,0);
    assert(gas_calls==start && field(0x50)==3);
    // The same RT hold should now drive backwards in the selected ratio.
    engine=true;tick();update(0,0);
    assert(gas_calls==start+1 && gas==-.8f && brake==0 && field(0x50)==1);
    check_pedals(0,.8f,0,0);expected_gear(11);
    engine=false;tick();check_pedals(0,.6f,0,.6f);expected_gear(11);
    shift_tap(PENGVIN_PAD_B);update(1,1);expected_gear(1);
    engine=true;toggle(token,1);tick();update(8,0);
    puts("PASS: parked manual entry without gearbox callbacks, X/B before startup, RT ignition, brake, reverse and restart.");
}
static void bike_test(void){
    on_foot=true;tick();motorcycle=true;
    put(0xc4,0);put(0xd4,6);put(0xd8,5);put(0xe4,-1);put(0xe8,0);
    on_foot=false;toggle(token,1);tick();update(0,0);expected_gear(1);
    int start=gas_calls,brakes=brake_calls;
    shift_tap(PENGVIN_PAD_X);update(5,0);expected_gear(11);
    assert(field(0x50)==1);
    check_pedals(0,.65f,.65f,0);tick();update(5,0);
    speed=1;forward_speed=-1;
    check_pedals(0,.35f,.35f,0);tick();update(5,0);expected_gear(11);
    assert(start==gas_calls && brakes==brake_calls);
    check_pedals(.3f,.9f,0,0);tick();update(5,0);
    assert(start==gas_calls && brake_calls==brakes+1 && brake==.3f);
    check_pedals(.65f,0,0,0);tick();assert(brake==.65f);
    speed=forward_speed=0;
    check_pedals(0,0,0,0);tick();update(5,0);expected_gear(11);
    engine=false;tick();check_pedals(0,.4f,0,.4f);tick();update(0,0);
    assert(field(0x50)==3);expected_gear(11);
    engine=true;tick();update(5,0);check_pedals(0,.4f,.4f,0);
    assert(field(0x50)==1);
    shift_tap(PENGVIN_PAD_B);update(0,0);expected_gear(1);
    check_pedals(0,.4f,0,.4f);tick();update(0,0);
    shift_tap(PENGVIN_PAD_B);update(1,1);expected_gear(2);
    shift_tap(PENGVIN_PAD_X);update(0,0);expected_gear(1);
    speed=forward_speed=4;shift_tap(PENGVIN_PAD_X);update(0,0);expected_gear(1);
    speed=forward_speed=0;shift_tap(PENGVIN_PAD_X);update(5,0);expected_gear(11);
    toggle(token,1);tick();update(5,0);expected_gear(1);
    check_pedals(.5f,.6f,.5f,.6f);
    // The same reverse-less layout on a car must not enable walking.
    on_foot=true;tick();motorcycle=false;pad(0,0);on_foot=false;
    toggle(token,1);tick();shift_tap(PENGVIN_PAD_X);update(0,0);expected_gear(1);
    toggle(token,1);tick();update(5,0);on_foot=true;tick();
    put(0xc4,1);put(0xd4,9);put(0xd8,8);put(0xe4,0);put(0xe8,1);
    on_foot=false;tick();update(8,0);
    puts("PASS: bike virtual R, original ratio range, analog RT to LT, brake priority, ignition, first, moving, D and car exclusion.");
}
static void menu_test(void){
    assert(!flags[manual_id]);pad(0,0);speed=0;put(0xc4,1);tick();update(8,0);
    toggle(token,1);tick();update(1,1);
    const uint32_t x=PENGVIN_PAD_X;
    prompt=true;tick();assert(pad(x,0)==x);tick();update(1,1);assert(pad(x,0)==x);
    prompt=false;tick();assert(pad(x,0)==x);pad(0,0);tick();update(1,1);
    // Refuel with or without a running engine and no prompt text.
    for(int running=0;running<2;running++){
        engine=running;tick();
        assert(!pad(x,0));tick();update(1,1);
        for(int i=0;i<6;i++){
            usleep(70000);tick();update(1,1);
            uint32_t buttons=pad(x,0);
            if(i>=3)assert(buttons==x);
        }
        pad(0,0);tick();update(1,1);expected_gear(1);
        if(shop_supported && running)list_open.post(list_open.user,list_open.hash,NULL,0,NULL);
        tick();
        assert(pad(PENGVIN_PAD_DPAD_UP,0)==PENGVIN_PAD_DPAD_UP);
        pad(0,0);
        for(int i=0;i<8;i++){usleep(95000);tick();update(1,1);}
        assert(pad(PENGVIN_PAD_B,0)==PENGVIN_PAD_B);
        if(shop_supported && running)list_close.post(list_close.user,list_close.hash,NULL,0,NULL);
        tick();update(1,1);expected_gear(1);
        assert(pad(PENGVIN_PAD_B,0)==PENGVIN_PAD_B);pad(0,0);
    }
    puts("PASS: held X opens service menu, B backs out without shifting, with or without list events.");
    assert(!pad(PENGVIN_PAD_B,0));pad(0,0);tick();update(2,2);
    assert(!pad(x,0));pad(0,0);tick();update(1,1);
    // At rest on a parking lot, including after a fade, both the HUD and
    // Mode switching must work without having to reach a minimum speed first.
    faded=true;tick();faded=false;fade_in=true;tick();fade_in=false;
    scripted=true;speed=4;tick();update(8,0);assert(pad(x,0)==x);pad(0,0);
    usleep(730000);tick();update(8,0);
    scripted=false;speed=0;tick();update(8,0);usleep(730000);tick();update(1,1);tick();update(1,1);
    scripted=true; // Without a new transition this must not suppress driving.
    for(int i=0;i<120;i++){
        speed=i<60?2.45f:0.f;
        tick();update(1,1);
        drew_dial=false;mod.overlay(mod.user,&hud);assert(drew_dial);
    }
    scripted=false;
    for(int i=0;i<2;i++){
        toggle(token,1);tick();
        assert(flags[manual_id]==(i==1));update(i?1:8,i?1:0);
    }
    uint32_t buttons[]={PENGVIN_PAD_B,x,PENGVIN_PAD_LEFT_SHOULDER,PENGVIN_PAD_RIGHT_SHOULDER};
    for(int scenario=0;scenario<3;scenario++){
        speed=0;interior=faded=scenario==1;frozen=scenario==2;
        if(scenario==0){
            if(shop_supported)shop_menu(1);
            else interior=true;
        }
        tick();faded=false;tick();update(8,0);
        drew_dial=false;mod.overlay(mod.user,&hud);assert(!drew_dial);
        for(unsigned j=0;j<4;j++){assert(pad(buttons[j],0)==buttons[j]);pad(0,0);tick();}
        assert(flags[manual_id]);
        if(scenario==0 && shop_supported)shop_menu(0);
        interior=frozen=false;tick();update(8,0);
        drew_dial=false;mod.overlay(mod.user,&hud);assert(!drew_dial);
        usleep(730000);tick();update(1,1);tick();update(1,1);
        mod.overlay(mod.user,&hud);assert(drew_dial);
    }
    if(shop_supported){
        shop_menu(1);tick();speed=3.f;tick();update(8,0);speed=0;usleep(730000);tick();update(1,1);
        drew_dial=false;mod.overlay(mod.user,&hud);assert(drew_dial);
    }
    for(int n=1;n<=4;n++){
        passenger=true;tick();passenger=false;
        put(0xc4,1);put(0xd4,n+1);put(0xd8,n);put(0xdc,0);
        pad(0,0);tick();tick();
        badge=0;mod.overlay(mod.user,&hud);
        // A short gearbox must never override the chosen mode.
        update(1,1);assert(badge==12);
        shift_tap(PENGVIN_PAD_X);update(0,0);
        shift_tap(PENGVIN_PAD_B);update(1,1);
        for(int g=2;g<=n;g++){shift_tap(PENGVIN_PAD_B);update(g,g);}
        shift_tap(PENGVIN_PAD_B);update(n,n);
        toggle(token,1);tick();update(n,0);
        badge=0;mod.overlay(mod.user,&hud);
        assert(!flags[manual_id] && badge==13);
        toggle(token,1);tick();update(1,1);
        assert(flags[manual_id]);
    }
    passenger=true;tick();passenger=false;put(0xd4,9);put(0xd8,8);tick();
    toggle(token,1);tick();update(8,0);
    printf("PASS: X prompts and holds, parking lot HUD and mode change, %s, menu buttons, fade, frozen car, HUD recovery at rest.\n",
        shop_supported?"shop open/close":"shop fallback without menu signal");
}
static pengvin_event_fn receive;
static uintptr_t receiver;
static uint64_t subscribe(uintptr_t ctx,Txt name,pengvin_event_fn cb,uintptr_t target){
    assert(name.len==16 && !memcmp(name.data,"foto-mode:active",16) && cb && target);
    receive=cb; receiver=target; return 42;
}
static bool unsubscribe(uintptr_t ctx,uint64_t id){
    assert(id==42 && receive);
    receive=NULL;return true;
}
static pengvin_phone_app_t tile;
static uint32_t phone_add(uintptr_t ctx,const pengvin_phone_app_t *a){
    assert(a->icon && a->icon_width==128 && a->icon_height==128);
    for(int y=0;y<128;y++)for(int x=0;x<128;x++){
        int dx=2*x-127,dy=2*y-127,r2=dx*dx+dy*dy;
        unsigned alpha=a->icon[4*(128*y+x)+3];
        if(r2>=129*129)assert(alpha==0);
        if(r2<=127*127)assert(alpha==255);
    }
    if(!shop_supported)return 0;
    tile=*a;return 7;
}
static uint32_t screen_hash;
static unsigned paints;
static bool phone_paint(uintptr_t ctx,uint32_t id,const uint8_t *rgba,size_t n){
    assert(id==7 && n==512*1024*4 && rgba);
    ++paints;
    screen_hash=0;
    for(size_t j=0;j<n;++j)screen_hash=screen_hash*31u+rgba[j];
    assert(rgba[4*(953*512+126)]==98);
    static int frame;
    const char *path=getenv("GTH_PREVIEW");
    if(path && (++frame==12 || frame==26 || frame==34 || frame==36 || frame==39 || frame==42 || (frame>=65 && frame<=79))){
        FILE *f=fopen(path,frame==12?"wb":"ab");assert(f && fwrite(rgba,1,n,f)==n);fclose(f);
    }
    return true;
}
static bool set_number(uintptr_t ctx,uint32_t id,int64_t v){
    if(id==return_id){assert(v>=1 && v<=10);return_speed=v;return true;}
    assert(id==cam_id);cam_lag=v;return true;
}

static bool set_scale(uintptr_t ctx,uint32_t id,double v){scale_value=v;return true;}
static void phone_test(void){
    if(!shop_supported){assert(!tile.user);return;}
    tile.on_opened(tile.user);
    tile.on_wheel(tile.user,-11); /* Controls, Transmission */
    tile.on_press(tile.user,PENGVIN_PHONE_ACCEPT,false);assert(flags[manual_id]);
    tile.on_press(tile.user,PENGVIN_PHONE_RIGHT,true);assert(flags[manual_id]);
    tile.on_press(tile.user,PENGVIN_PHONE_LEFT,false);assert(!flags[manual_id]);mode_changes=0;
    tile.on_wheel(tile.user,2); /* General, HUD size */
    tile.on_press(tile.user,PENGVIN_PHONE_RIGHT,false);assert(scale_value==1.1);
    tile.on_press(tile.user,PENGVIN_PHONE_LEFT,false);assert(scale_value==1.);
    scale_value=1.8;
    tile.on_press(tile.user,PENGVIN_PHONE_RIGHT,false);assert(scale_value==0.6);
    tile.on_press(tile.user,PENGVIN_PHONE_LEFT,false);assert(scale_value==1.8);
    scale_value=1.;
    tile.on_press(tile.user,PENGVIN_PHONE_DOWN,false);
    tile.on_press(tile.user,PENGVIN_PHONE_RIGHT,false);assert(flags[race_id]);
    tile.on_press(tile.user,PENGVIN_PHONE_LEFT,false);assert(!flags[race_id]);
    tile.on_wheel(tile.user,10); /* Forward swing */
    tile.on_press(tile.user,PENGVIN_PHONE_LEFT,false);assert(cam_lag==9);
    tile.on_press(tile.user,PENGVIN_PHONE_RIGHT,false);assert(cam_lag==10);
    tile.on_press(tile.user,PENGVIN_PHONE_RIGHT,false);assert(cam_lag==0);
    tile.on_press(tile.user,PENGVIN_PHONE_LEFT,false);assert(cam_lag==10);
    tile.on_press(tile.user,PENGVIN_PHONE_ACCEPT,false);assert(cam_lag==0);
    tile.on_press(tile.user,PENGVIN_PHONE_LEFT,false);assert(cam_lag==10);
    tile.on_wheel(tile.user,-3); /* Return speed */
    assert(return_speed==5 && flags[auto_return_id]);
    /* Locked while Auto is on. */
    tile.on_press(tile.user,PENGVIN_PHONE_LEFT,false);assert(return_speed==5);
    tile.on_press(tile.user,PENGVIN_PHONE_UP,false);
    tile.on_press(tile.user,PENGVIN_PHONE_ACCEPT,false);assert(!flags[auto_return_id]);
    tile.on_press(tile.user,PENGVIN_PHONE_DOWN,false);
    for(int i=0;i<5;i++)tile.on_press(tile.user,PENGVIN_PHONE_LEFT,true);
    assert(return_speed==1);
    tile.on_press(tile.user,PENGVIN_PHONE_LEFT,false);assert(return_speed==10);
    tile.on_press(tile.user,PENGVIN_PHONE_RIGHT,false);assert(return_speed==1);
    for(int i=0;i<10;i++)tile.on_press(tile.user,PENGVIN_PHONE_RIGHT,true);
    assert(return_speed==10);
    tile.on_press(tile.user,PENGVIN_PHONE_ACCEPT,false);assert(return_speed==1);
    for(int i=0;i<4;i++)tile.on_press(tile.user,PENGVIN_PHONE_RIGHT,false);
    for(int i=0;i<16;i++)tile.on_press(tile.user,PENGVIN_PHONE_DOWN,false);
    tile.on_press(tile.user,PENGVIN_PHONE_LEFT,false);assert(return_speed==4);
    tile.on_press(tile.user,PENGVIN_PHONE_RIGHT,false);
    assert(return_speed==5 && cam_lag==10 && reverse_lag==10 && sensitivity==10);
    assert(!tile.on_press(tile.user,PENGVIN_PHONE_BACK,false));
    tile.on_closed(tile.user,PENGVIN_PHONE_CLOSED_BACK);
}
static void page_test(void){
    if(!shop_supported)return;
    const uint32_t lb=PENGVIN_PAD_LEFT_SHOULDER,rb=PENGVIN_PAD_RIGHT_SHOULDER;
    phone_mode=2;pad(0,0);tick();
    tile.on_opened(tile.user);
    uint32_t camera=screen_hash;
    tile.on_wheel(tile.user,-4);uint32_t steering=screen_hash;
    tile.on_wheel(tile.user,-3);uint32_t general=screen_hash;
    tile.on_wheel(tile.user,-4);uint32_t controls=screen_hash;
    tile.on_wheel(tile.user,-2); // middle of Controls
    unsigned before=paints;
    assert(!pad(rb,0));tick();assert(screen_hash==camera);
    assert(!pad(rb,0));tick();assert(paints==before+1);
    pad(0,0);assert(!pad(lb,0));tick();assert(screen_hash==controls);
    pad(0,0);assert(!pad(lb,0));tick();assert(screen_hash==general);
    pad(0,0);assert(!pad(lb,0));tick();assert(screen_hash==steering);
    pad(0,0);assert(!pad(lb|rb,0));tick();assert(screen_hash==steering);
    pad(0,0);assert(!pad(rb,0));pad(0,0);tick();assert(screen_hash==general);
    assert(!pad(rb,0));tile.on_closed(tile.user,PENGVIN_PHONE_CLOSED_CALL);
    before=paints;phone_mode=0;tick();usleep(330000);tick();
    assert(!pad(rb,0));pad(0,0);tick();
    assert(paints==before && !overridden[0] && !overridden[1]);
    puts("PASS: phone page jumps, wrap, tap, hold, simultaneous press and closing during RB.");
}
static void layout_test(void){
    if(!shop_supported)return;
    const uint32_t lb=PENGVIN_PAD_LEFT_SHOULDER,rb=PENGVIN_PAD_RIGHT_SHOULDER;
    const uint32_t left=PENGVIN_PAD_DPAD_LEFT,right=PENGVIN_PAD_DPAD_RIGHT;
    const uint32_t x=PENGVIN_PAD_X,b=PENGVIN_PAD_B;
    flags[manual_id]=true;
    phone_mode=2;tile.on_opened(tile.user);pad(0,0);tick();
    tile.on_wheel(tile.user,-12);
    tile.on_press(tile.user,PENGVIN_PHONE_ACCEPT,false);
    assert(!flags[custom_id]);
    tile.on_wheel(tile.user,-3);tile.on_press(tile.user,PENGVIN_PHONE_ACCEPT,false);
    assert(!flags[share_id]);tile.on_press(tile.user,PENGVIN_PHONE_ACCEPT,false);
    assert(flags[share_id]);tile.on_wheel(tile.user,3);
    tile.on_press(tile.user,PENGVIN_PHONE_UP,false); /* Transmission, also in Vanilla */
    tile.on_press(tile.user,PENGVIN_PHONE_ACCEPT,false);
    assert(!flags[manual_id]);
    tile.on_closed(tile.user,PENGVIN_PHONE_CLOSED_BACK);phone_mode=0;
    tick();update(8,0);
    uint32_t commands[]={lb,rb,left,right,x,b,lb|rb,PENGVIN_PAD_VIEW,PENGVIN_PAD_DPAD_DOWN|PENGVIN_PAD_A};
    uint32_t mw=mode_writes,bw=beam_writes;
    bool running=engine;
    for(int i=0;i<9;i++){
        assert(pad(commands[i],0)==commands[i]);tick();assert(!pad(0,0));tick();
    }
    extra_buttons=PENGVIN_PAD_EXTRA_GUIDE;tick();extra_buttons=0;tick();
    assert(!flags[manual_id]);toggle(token,1);tick();
    assert(flags[manual_id] && engine==running && !overridden[0] && !overridden[1]);
    assert(mw==mode_writes && bw==beam_writes);
    phone_mode=2;tile.on_opened(tile.user);tile.on_wheel(tile.user,-12);
    tile.on_press(tile.user,PENGVIN_PHONE_RIGHT,false);
    assert(flags[custom_id] && flags[manual_id]);
    tile.on_closed(tile.user,PENGVIN_PHONE_CLOSED_BACK);phone_mode=0;tick();
    choices[first_choice]=2;choices[first_choice+1]=3;
    choices[first_choice+4]=0;choices[first_choice+5]=1;
    usleep(240000);tick();pad(0,0);tick();
    assert(choices[first_choice+2]==4 && choices[first_choice+3]==5);
    assert(!pad(left,0));assert(pad(0,0)==left);tick();
    assert(mw==mode_writes && bw==beam_writes);
    puts("PASS: live Vanilla and Custom switch, manual preference, raw buttons and collision-free assignments.");
}
static uintptr_t plate_pattern(uintptr_t start,size_t len,Txt pattern){(void)len;(void)pattern;return start==base?setup:0;}
static int start(char *library){
    void *lib=dlopen(library,RTLD_NOW|RTLD_LOCAL);
    if(!lib){puts(dlerror());return 2;}
    pengvin_mod_entry_fn enter=(pengvin_mod_entry_fn)dlsym(lib,"pengvin_mod_entry");
    assert(enter);
    static pengvin_host_api_t h;
    memset(&h,1,sizeof(h));
    h.abi_version=1;h.size=sizeof(h);h.title_base=base;h.title_timestamp=0x6af783d4;h.title_image_size=0xb06d000;
    if(compare)h.data_dir=PENGVIN_UTF8_LIT(".");
    h.mod_id=PENGVIN_UTF8_LIT("grand-theft-horizon");h.log=logfn;h.toast=toast;
    h.config.register_choice=choice;h.config.get_choice=gc;h.config.set_choice=sc;
    h.config.register_bool=rb;h.config.register_int=ri;h.config.register_float=rf;
    h.config.get_bool=gb;h.config.set_bool=sb;h.config.get_int=gi;h.config.get_float=gf;
    h.natives.invoke=native;h.natives.on_script_thread=yes;
    h.native_watch.watch=watch_shop;h.native_watch.unwatch=unwatch_shop;
    h.phone.add=phone_add;h.phone.paint=phone_paint;h.config.set_int=set_number;h.config.set_float=set_scale;
    h.input.pad_vendor=pad_vendor;h.input_more.pad_extras=extras;
    h.phone.state=phone;h.input.is_key_down=key;h.input.window_focused=yes;h.input_more.mouse_buttons=mb;
    h.memory.read=read_mock;h.memory.write=write_mock;h.memory.is_readable=known;h.memory.call_win64=lookup;h.memory.find_pattern=plate_pattern;
    h.actions.register_action=action;h.hooks.stage_entry=stage;h.hooks.stage_call=cam_stage;
    h.events.subscribe=subscribe;h.events.unsubscribe=unsubscribe;
    mod.size=sizeof(mod);
    assert(enter(&h,&mod));
    assert(mod.tick&&mod.on_gamepad&&mod.overlay&&pre&&post&&toggle);
    memset(&hud,1,sizeof(hud));
    hud.size=sizeof(hud);hud.width=3840;hud.height=2160;
    hud.draw_mesh=mesh;hud.rect=shape;hud.line=stroke;hud.circle=circle;hud.image_load_memory=load;hud.image_release_memory=release;hud.image_draw_memory=draw;
    put(0x50,1);put(0xc4,6);put(0xd4,9);put(0xd8,8);put(0xdc,0);put(0xe4,0);put(0xe8,1);put(0x28,0x50000000);
    assert(airport && mod.on_key && receive && sites==2 && reverse_id && return_id && next==27 && upshift && downshift && share_id && custom_id && race_id);
    assert(flags[manual_id] && flags[race_id] && return_speed==4);
    // Exercise legacy saved settings independently of fresh-install defaults.
    flags[manual_id]=flags[race_id]=false;return_speed=5;
    return 0;
}
static int timers;
static void diag_measure(uintptr_t ctx,Txt t,float scale,float *w,float *h){
    *w=t.len*8.f*scale; *h=16.f*scale;
}
static void diag_text(uintptr_t ctx,float x,float y,Txt t,float scale,float r,float g,float b,float a,int32_t align){
    assert(t.len>10 && !memcmp(t.data,"Kameratest",10) && x>0 && y>0 && scale>0);
    timers++;
}
static pengvin_pad_t sample_pad(void){
    pengvin_pad_t p={0};
    assert(!mod.on_gamepad(mod.user,0,true,&p));
    return p;
}
static void neutral(void){
    pengvin_pad_t p=sample_pad();
    assert(!p.left_trigger && !p.right_trigger && !p.left_x);
}
static void trial_frame(uint32_t time, int leg){
    int before=cam_writes;
    mod.tick(mod.user,time/25,0.025,true);
    update(8,0);
    render(true);
    if(!leg)assert(before==cam_writes);
    assert(!flags[manual_id] && !mode_changes && cam_lag==6);
}
static int compare_test(void){
    hud.text=diag_text;hud.measure=diag_measure;
    flags[hud_id]=false;
    cam_lag=reverse_lag=6;sensitivity=4;
    speed=forward_speed=0;
    neutral();tick();update(8,0);tick();
    assert(!*cam_gate);
    // No unattended start on moving vehicle or a queued shortcut after a pause.
    speed=forward_speed=1;
    airport(token,2);tick();neutral();assert(messages==1);
    speed=forward_speed=0;
    pause_game=true;airport(token,2);tick();pause_game=false;tick();neutral();assert(messages==2);
    // Taking over during countdown cancels the leg, even after re-centring.
    airport(token,2);trial_frame(0,0);
    pengvin_pad_t override={.left_x=.7f,.right_trigger=.84f};
    mod.on_gamepad(mod.user,0,true,&override);
    assert(override.left_x>.45f && override.right_trigger==.84f);
    neutral();tick();assert(messages==3);
    pengvin_pad_t first[960]={0};
    game_time=UINT32_MAX-4000u;
    for(int leg=0;leg<2;leg++){
        // Each leg needs a fresh action at rest, also after aborting leg 2.
        if(leg){
            airport(token,2);trial_frame(0,1);airport(token,2);tick();
            assert(messages==5);
        }
        int prior=cam_writes;
        airport(token,2);
        for(int i=0;i<960;i++){
            int t=i*25;
            speed=forward_speed=((t>=3450 && t<11000) || (t>12400 && t<22700))?10.f:0.f;
            game_time+=25;
            trial_frame(t,leg);
            pengvin_pad_t p=sample_pad();
            if(t%500==0) mod.overlay(mod.user,&hud);
            if(!leg) first[i]=p;
            else assert(p.left_x==first[i].left_x && p.left_trigger==first[i].left_trigger &&
                        p.right_trigger==first[i].right_trigger);
            if(t<3000 || t>=22700)assert(!p.right_trigger && !p.left_trigger && !p.left_x);
            if(t==6000)assert(p.left_x<-.35f);
            if(t==6950)assert(p.left_x>.35f);
            if(t==8500)assert(p.left_x<-.6f);
            if(t==10500)assert(p.left_trigger>.7f);
            if(t==15000)assert(p.left_x==1.f && p.right_trigger==1.f);
            if(t==21600)assert(p.left_trigger>.8f);
            // Give the real-time camera handoff a chance to move in a fast simulation.
            if(i%30==0)usleep(3000);
        }
        assert(leg?cam_writes>prior:cam_writes==prior);
        game_time+=25;
        tick();neutral();
        assert(messages==(leg?6:4));
        for(int i=0;i<75;i++){game_time+=25;tick();neutral();}
    }
    assert(timers==96 && !mode_changes && !flags[manual_id]);
    // Verify that a new pair starts at leg one and can be interrupted mid-drive.
    airport(token,2);
    for(int i=0;i<=40;i++){
        game_time+=100;trial_frame(i*100,0);
        if(i==40)assert(sample_pad().right_trigger>.45f);else sample_pad();
    }
    assert(!mod.on_key(mod.user,0x57,true,1,0));
    neutral();tick();neutral();
    assert(messages==7);
    // A real-time simulated rotation, no hotkey and no synthetic pad input.
    // 3 degrees per frame at roughly 50 Hz. The vehicle crosses +/-180°.
    float cs=1.f,sn=0.f;
    speed=forward_speed=7.f;
    for(int i=0;i<270;i++){
        game_time+=20;
        body_pose[0]=body_pose[5]=cs;body_pose[1]=sn;body_pose[4]=-sn;
        neutral();tick();update(8,0);
        memcpy(cam_pose,body_pose,sizeof(cam_pose));
        cam_pose[12]=12.f-4.69846f*cs-1.7101f*sn;
        cam_pose[13]=12.f-4.69846f*sn+1.7101f*cs;
        cam_pose[14]=1.7f;
        render(false);
        float nx=cs*.998629535f-sn*.052335956f;
        sn=sn*.998629535f+cs*.052335956f;
        cs=nx;
        usleep(20000);
    }
    assert(messages==7);
    mod.shutdown(mod.user);
    assert(!access("donut-1.0.1-camera.csv",R_OK));
    puts("PASS: Ctrl+F8, guarded starts, countdown, clock wrap, identical pad curves, zero vanilla writes, Horizon writes, abort/retry on both legs, no settings changes.");
    return 0;
}
int main(int argc,char **argv){
    if(argc==3 && !strcmp(argv[2],"--keys")){
        assert(!start(argv[1]));
        speed=forward_speed=0;put(0xc4,1);
        tick();update(8,0);tick();
        downshift(token,3);tick();update(8,0);assert(!reverse_lit);
        toggle(token,1);tick();update(1,1);
        key_s=true;downshift(token,3);tick();update(0,0);
        assert(reverse_lit && brake==1 && gas==0);
        key_s=false;keyboard=true;tick();update(0,0);
        assert(gas==-1 && brake==0);
        keyboard=false;upshift(token,4);tick();update(1,1);assert(!reverse_lit);
        keyboard=true;upshift(token,4);tick();update(2,2);
        downshift(token,3);tick();update(1,1);
        phone_mode=2;downshift(token,3);tick();update(8,0);
        phone_mode=0;keyboard=false;usleep(330000);tick();update(1,1);
        assert(!reverse_lit);
        puts("PASS: keyboard only, auto, W/S, reverse, both shifts, phone.");
        return 0;
    }
    if(argc==3 && !strcmp(argv[2],"--compare")){
        compare=true;
        assert(!start(argv[1]));
        return compare_test();
    }
    assert(argc==2 || (argc==3 && !strcmp(argv[2],"--no-shop-event")));
    shop_supported=argc==2;
    assert(!start(argv[1]));phone_test();
    pad(0,0);tick();update(8,0);tick();
    pengvin_pad_t stock={.left_x=.12345f};mod.on_gamepad(mod.user,0,true,&stock);assert(stock.left_x==.12345f);
    for(sensitivity=1;sensitivity<=10;sensitivity++){
        tick();pengvin_pad_t steering={.left_x=.1f,.right_x=.05f};
        mod.on_gamepad(mod.user,0,true,&steering);
        assert(__builtin_fabsf(steering.left_x-.01f*sensitivity)<.00001f && steering.right_x==.05f);
    }
    sensitivity=10;pad(0,0);tick();
    mode_switching();
    assert(!flags[race_id]);
    extra_buttons=PENGVIN_PAD_EXTRA_CREATE;tick();assert(engine);
    extra_buttons=0;tick();
    extra_buttons=PENGVIN_PAD_EXTRA_GUIDE;tick();assert(!engine && !flags[race_id]);
    for(int i=0;i<5;i++){tick();assert(!engine);}
    extra_buttons=0;tick();assert(!engine);
    extra_buttons=PENGVIN_PAD_EXTRA_GUIDE;tick();assert(engine);
    extra_buttons=0;tick();
    vendor=PENGVIN_PAD_VENDOR_PLAYSTATION;tick();
    extra_buttons=PENGVIN_PAD_EXTRA_GUIDE;tick();assert(engine);
    vendor=PENGVIN_PAD_VENDOR_XBOX;tick();assert(engine);
    extra_buttons=0;tick();
    for(int i=0;i<6;i++){assert(!pad(PENGVIN_PAD_VIEW,0));usleep(70000);tick();update(8,0);}assert(trunk_open);
    assert(!pad(0,0));usleep(10000);tick();
    for(int i=0;i<6;i++){assert(!pad(PENGVIN_PAD_VIEW,0));usleep(70000);tick();update(8,0);}assert(!trunk_open);
    assert(!pad(0,0));tick();
    assert(!pad(PENGVIN_PAD_VIEW,0));assert(pad(0,0)==PENGVIN_PAD_VIEW);usleep(90000);tick();assert(!pad(0,0)&&!trunk_open);
    puts("PASS: View tap opens the map, View hold opens and closes the trunk.");
    on_foot=true;tick();
    for(int i=0;i<6;i++){assert(!pad(PENGVIN_PAD_VIEW,0));usleep(70000);tick();}
    assert(trunk_open);assert(!pad(0,0));tick();
    assert(!pad(PENGVIN_PAD_VIEW,0));assert(pad(0,0)==PENGVIN_PAD_VIEW);usleep(90000);tick();assert(!pad(0,0));
    player_x=30.f;usleep(250000);tick();
    for(int i=0;i<6;i++){assert(pad(PENGVIN_PAD_VIEW,0)==PENGVIN_PAD_VIEW);usleep(70000);tick();}
    assert(trunk_open && !pad(0,0));
    player_x=2.f;tick();
    for(int i=0;i<6;i++){pad(PENGVIN_PAD_VIEW,0);usleep(70000);tick();}
    assert(!trunk_open);pad(0,0);
    on_foot=false;tick();update(8,0);
    puts("PASS: trunk on foot only beside the last driven car.");
    assert(!flags[manual_id] && mode_changes==4);
    puts("PASS: Xbox Guide toggles the engine once per press and leaves the HUD style alone.");
    toggle(token,1);tick();update(6,6);
    assert(!pad(PENGVIN_PAD_B,0));
    for(int i=0;i<4;i++){usleep(70000);tick();update(6,6);}
    assert(pad(PENGVIN_PAD_B,0)==PENGVIN_PAD_B);
    assert(pad(PENGVIN_PAD_B,0)==PENGVIN_PAD_B);
    pad(0,0);tick();update(6,6);
    assert(!pad(PENGVIN_PAD_B,0));pad(0,0);
    tick();update(7,7);put(0xc4,7);update(7,7);tick();
    usleep(125000);update(7,7);tick();
    assert(mph_id && flags[mph_id] && speed==25.f);
    expect_speed(true,56);
    assert(classic_distance_unit==40);
    if(getenv("GTH_CLASSIC"))capture=fopen(getenv("GTH_CLASSIC"),"w");
    expect_speed(false,90);
    assert(classic_distance_unit==39);
    if(capture){fclose(capture);capture=NULL;}
    expect_speed(true,56);
    assert(drew_speed&&drew_gear&&drew_mode&&drew_dial&&drew_bar);
    puts("PASS: live HUD switch at 25 m/s, 56 mph -> 90 km/h -> 56 mph.");
    flags[race_id]=true;
    engine_rad_s=670.f;update(7,7);tick();
    mod.overlay(mod.user,&hud);
    assert(status_count==3 && !arrow[0] && !arrow[1] && lamp_state==0);
    assert(trip_suffix==140 && find_id(156) && racing_gauges[1] && racing_gauges[2] && segments==0 && blue_count==0 && meshes>=10);
    flags[mph_id]=false;engine_rad_s=605.f;
    pengvin_pad_t demo={.left_x=-.36f,.right_trigger=.84f};
    mod.on_gamepad(mod.user,0,true,&demo);
    update(7,7);tick();
    if(getenv("GTH_DRAW"))capture=fopen(getenv("GTH_DRAW"),"w");
    mod.overlay(mod.user,&hud);
    if(capture){fclose(capture);capture=NULL;}
    assert(trip_suffix==139 && find_id(155) && racing_gauges[0] && segments==0 && blue_count==0 && meshes>=20);
    assert(status_count==6 && conditions_seen==15 && find_id(154));
    low=true;usleep(95000);tick();update(7,7);tick();mod.overlay(mod.user,&hud);
    assert(status_count==9 && lamp_state==1);
    high=true;usleep(95000);tick();update(7,7);tick();mod.overlay(mod.user,&hud);
    assert(status_count==12 && lamp_state==2);
    high=low=false;
    check_signals();
    puts("PASS: Racing status row, inactive and flashing indicators, low and high beams.");
    pad(0,0);flags[race_id]=false;flags[mph_id]=true;engine_rad_s=300.f;
    tick();update(7,7);
    puts("PASS: live Racing HUD, continuous rings, no shift strip and both speed scales.");
    assert(!pad(PENGVIN_PAD_X,0));pad(0,0);tick();update(6,6);put(0xc4,6);
    keyboard=true;tick();update(6,6);keyboard=false;
    for(int i=0;i<5;i++){usleep(40000);tick();update(6,6);}
    pad(0,0.7f);tick();update(6,6);
    mouse=2;tick();update(6,6);mouse=0;
    toggle(token,1);tick();update(8,0);
    direct_lights();
    hazards();
    check_signals();
    signal_changes();
    if(!brake_onset())return 3;
    handbrake_blips();
    manual_braking();
    put(0xc4,1);pad(0,0);tick();update(8,0);toggle(token,1);tick();update(1,1);
    // A home object alone, without phone activity or menu input, is passive.
    phone_mode=7;tick();update(1,1);badge=0;mod.overlay(mod.user,&hud);assert(badge==12);
    // Home -> title Messages (HOME but neither FREE nor a mod tile).
    phone_mode=1;tick();update(8,0);
    phone_mode=6;
    const uint32_t navigation[]={PENGVIN_PAD_X,PENGVIN_PAD_B,PENGVIN_PAD_DPAD_LEFT,
        PENGVIN_PAD_DPAD_RIGHT,PENGVIN_PAD_LEFT_SHOULDER,PENGVIN_PAD_RIGHT_SHOULDER};
    for(int k=0;k<6;k++){
        usleep(75000);tick();update(8,0);
        assert(pad(navigation[k],0)==navigation[k]);pad(0,0);
        tick();update(8,0);
    }
    badge=0;mod.overlay(mod.user,&hud);assert(badge==12 && flags[manual_id]);
    if(shop_supported){
        pengvin_native_watch_desc_t back=phone_watches[0],close=phone_watches[1],open=phone_watches[2];
        uint64_t screen[]={0xDD4396C6,703},control[]={0,0x308588E6};
        // An app entered directly with no home flag still captures menu Back.
        phone_mode=3;back.post(back.user,back.hash,control,2,NULL);
        tick();update(8,0);assert(pad(PENGVIN_PAD_B,0)==PENGVIN_PAD_B);pad(0,0);
        // Same underlying home, but an actual call has taken over.
        phone_mode=6;open.post(open.user,open.hash,screen,2,NULL);
        tick();update(1,1);
        assert(!pad(PENGVIN_PAD_B,0));pad(0,0);tick();update(2,2);
        assert(!pad(PENGVIN_PAD_X,0));pad(0,0);tick();update(1,1);
        close.post(close.user,close.hash,&screen[1],1,NULL);
        tick();update(8,0);assert(pad(PENGVIN_PAD_X,0)==PENGVIN_PAD_X);pad(0,0);
    }
    puts("PASS: Messages keeps automatic shifting and native navigation beyond the menu debounce.");
    for(int i=1;i<=5;i++){
        phone_mode=i;
        flags[race_id]=(i%2==0);
        tick();badge=0;mod.overlay(mod.user,&hud);assert(badge==12);
        for(int j=0;j<4;j++){usleep(95000);tick();update(i<=2?8:1,i<=2?0:1);}
        uint32_t buttons[]={PENGVIN_PAD_B,PENGVIN_PAD_X,PENGVIN_PAD_Y,PENGVIN_PAD_A,PENGVIN_PAD_DPAD_RIGHT,PENGVIN_PAD_DPAD_DOWN|PENGVIN_PAD_A};
        for(int k=0;k<6;k++){
            assert(pad(buttons[k],0)==((i>=3 && (k<2 || k==4))?0:buttons[k]));pad(0,0);
            tick();
            int gear=k==0?2:1;
            update(i<=2?8:gear,i<=2?0:gear);
        }
    }
    // The incoming prompt precedes the phone task. B declines without shifting.
    phone_mode=0;phone_prompts=2;tick();assert(pad(PENGVIN_PAD_B,0)==PENGVIN_PAD_B);
    phone_prompts=0;tick();pad(0,0);tick();update(1,1);phone_mode=5;
    // Only the native hang-up row remains. GTA sees B from the first sample.
    phone_prompts=1;tick();assert(pad(PENGVIN_PAD_B,0)==PENGVIN_PAD_B);pad(0,0);tick();update(2,2);
    assert(!pad(PENGVIN_PAD_X,0));pad(0,0);tick();update(1,1);
    for(int i=0;i<5;i++){
        assert(pad(PENGVIN_PAD_B,0)==PENGVIN_PAD_B);usleep(70000);tick();update(1,1);
    }
    pad(0,0);tick();update(1,1);phone_prompts=0;tick();
    puts("PASS: incoming and ongoing phone B handling, no shift on hold.");
    // During a call at rest, X selects R and RT drives backwards.
    assert(!pad(PENGVIN_PAD_X,0));pad(0,0);tick();update(0,0);
    pedals(0,.82f);tick();update(0,0);assert(gas==-.82f && brake==0.f);
    pad(PENGVIN_PAD_B,0);pad(0,0);tick();update(1,1);
    flags[race_id]=false;phone_mode=0;assert(flags[manual_id]);
    for(int i=0;i<4;i++){usleep(95000);tick();update(1,1);}
    assert(!pad(PENGVIN_PAD_B,0));pad(0,0);tick();update(2,2);
    toggle(token,1);tick();update(8,0);
    seat_transitions();
    weapon_test();
    parked_entry_test();
    bike_test();
    menu_test();
    camera_test();
    // The phone button guard must not block reverse camera tracking after closing.
    reverse_lag=1;speed=4;forward_speed=-4;tick();assert(*cam_gate);
    reverse_lag=10;speed=forward_speed=10;
    for(int i=0;i<5;i++){usleep(70000);tick();update(8,0);}
    reverse_camera_test();
    puts("PASS: held hazards, dual lamp overrides, HUD sync, native burnout input, release to LT brake, holster on driver entry.");
    page_test();layout_test();
    pause_game=true;tick();assert(pad(PENGVIN_PAD_RIGHT_SHOULDER,0)==PENGVIN_PAD_RIGHT_SHOULDER);
    pause_game=false;passenger=true;tick();assert(pad(PENGVIN_PAD_LEFT_SHOULDER,0)==PENGVIN_PAD_LEFT_SHOULDER);
    mod.shutdown(mod.user);
    for(int i=0;i<3;i++)assert(!phone_watches[i].post);
    assert(!shop.post && !list_open.post && !list_close.post && !receive);
    puts("PASS: phone, direct beam toggles, stationary clutch, map placement, native mod binary, F6, M6/M7, initial LT and short taps, handbrake blips, 1440 brake cycles, clutch, analog overlap, stop shift, RT in R, LT brake, flashing arrows, rollback, HUD, keyboard, mouse, lights, pad, menus and passenger.");
    return 0;
}
