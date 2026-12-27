import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import St from 'gi://St';
import Cogl from 'gi://Cogl';
import Clutter from 'gi://Clutter';
import Mtk from 'gi://Mtk';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import {place,stageRect} from './placement.js';
const iface='org.gnome.Shell.Extensions.InkFlow';
const path='/org/gnome/Shell/Extensions/InkFlow';
const fx='org.fcitx.Fcitx5';
const slotSize=1152*384*4+4096;
const pagerWidth=62,pagerHeight=32,pagerGap=5;
const trace=GLib.getenv('INKFLOW_PRIVATE_TEST')==='yes';
const debug=s=>{if(trace)console.log('InkFlowPanel '+s);};
const input=t=>[...t].map(k=>`<arg type="${k}" direction="in"/>`).join('');
const xml=`<node><interface name="${iface}">
<method name="Bind">${input('h')}</method>
<method name="Present">${input('uuusiiiidbs')}</method>
<method name="Move">${input('uiiiidbs')}</method>
<method name="Commit">${input('u')}</method>
<method name="Hide"/><method name="Release"/></interface></node>`;
const Surface=GObject.registerClass(class InkFlowCandidateSurface extends Clutter.Actor {
    vfunc_pick(pc) {
        if(this.should_pick(pc))
            for(const b of this.boxes??[])pc.log_pick(b,this);
    }
});
function guard(x,reason){if(!x)throw Error(reason);}
export default class InkFlowExtension extends Extension {
    enable(){
        this._alive=true;
        this._serial=0;this._latest=0;this._shown=0;this._pending=0;
        this._owner=null;this._signals=[];this._windowSignals=[];
        this._panel=new Surface({reactive:true,visible:false,name:'inkflow-candidates'});
        this._panel.boxes=[];
        this._panel.connect("destroy",()=>{this._panel=null;});
        Main.layoutManager.addChrome(this._panel,{affectsStruts:false,trackFullscreen:false});
        // Separate chrome preserves the theme's canvas and nonrectangular hit regions.
        this._paging=0;
        this._pager=new St.BoxLayout({name:'inkflow-pager',visible:false,reactive:true,
            width:pagerWidth,height:pagerHeight,
            style:'background-color: #25262a; border: 1px solid #505157; border-radius: 12px;'});
        this._arrows=[1,2].map(direction=>{
            const b=new St.Button({can_focus:false,track_hover:true,x_expand:true,
                child:new St.Icon({icon_name:direction===1?'go-previous-symbolic':'go-next-symbolic',icon_size:16})});
            const paint=()=>b.set_style('color: white; border-radius: 11px; background-color: '+
                (b.pressed?'#61636a':b.hover&&b.reactive?'#43454b':'transparent')+';');
            b.connect('notify::hover',paint);
            b.connect('notify::pressed',paint);
            b.connect('notify::reactive',paint);
            b.connect('button-press-event',()=>{
                this._pagePress=this._shown;
                return Clutter.EVENT_PROPAGATE;
            });
            b.connect('clicked',()=>this._turn(this._pagePress,direction));
            this._pager.add_child(b);
            paint();
            return b;
        });
        // Read only on activation and preference changes, never while rendering a frame.
        const settings=Gio.File.new_for_path(GLib.build_filenamev(
            [GLib.get_user_data_dir(),'inkflow-studio','applications.conf']));
        const reload=()=>{
            const serial=++this._localeSerial;
            settings.load_contents_async(null,(file,result)=>{
                let code;
                try {
                    const [,bytes]=file.load_contents_finish(result);
                    code=/^ui_language=(zh-CN|zh-TW|en)$/m.exec(new TextDecoder().decode(bytes))?.[1];
                } catch {}
                if(!this._alive||serial!==this._localeSerial)return;
                this._language=code||this._systemLanguage();
                this._arrows[0].accessible_name=this._tr('上一页','上一頁','Previous page');
                this._arrows[1].accessible_name=this._tr('下一页','下一頁','Next page');
            });
        };
        this._language=this._systemLanguage();
        this._localeSerial=this._localeSerial??0;
        try {
            this._localeMonitor=settings.monitor_file(Gio.FileMonitorFlags.NONE,null);
            this._on(this._localeMonitor,'changed',reload);
        } catch { this._localeMonitor=null; }
        reload();
        Main.layoutManager.addChrome(this._pager,{affectsStruts:false,trackFullscreen:false});
        for(const actor of [this._panel,this._pager])
            this._on(actor,'scroll-event',(_,e)=>this._scroll(e));
        this._on(this._panel,'button-press-event',(a,e)=>{
            const [ok,x,y]=a.transform_stage_point(...e.get_coords());
            this._down=ok?this._row(x,y):-1;
            this._closeMenu();
            this._button=e.get_button();
            this._press=[1,3].includes(this._button)&&this._shown===this._latest&&this._usable()?this._shown:0;
            return Clutter.EVENT_STOP;
        });
        this._on(this._panel,'button-release-event',(a,e)=>{
            const p=this._press;this._press=0;
            if(p&&p===this._latest&&this._shown===p&&this._usable()&&e.get_button()===this._button){
                const [ok,x,y]=a.transform_stage_point(...e.get_coords());
                if(ok&&this._bands?.some(([l,t,r,b])=>l<=x&&x<r&&t<=y&&y<b)){
                    const down=this._down;
                    if(down>=0&&down===this._row(x,y)){
                        if(this._button===3){
                            this._manage(p,down,...e.get_coords());
                            return Clutter.EVENT_STOP;
                        }
                        debug('click '+p);
                        this._send('Pick',new GLib.Variant('(uddu)',[p,x,y,down]));
                    }
                }
            }
            return Clutter.EVENT_STOP;
        });
        this._on(global.display,'notify::focus-window',()=>this._hide());
        this._on(Main.overview,'showing',()=>this._hide());
        this._on(Main.sessionMode,'updated',()=>{if(Main.sessionMode.isLocked)this._hide();});
        this._on(Main.layoutManager,'monitors-changed',()=>this._hide());
        this._bus=Gio.DBus.session;
        const info=Gio.DBusNodeInfo.new_for_xml(xml).interfaces[0];
        this._key=this._bus.register_object(path,info,(c,s,p,i,m,a,inv)=>this._receive(s,m,a,inv),null,null);
        this._watch=Gio.bus_watch_name_on_connection(this._bus,fx,Gio.BusNameWatcherFlags.NONE,
            (bus,name,owner)=>{this._reset();this._owner=owner;this._send('Available');},
            ()=>{this._owner=null;this._reset();});
        debug('enabled');
    }
    _systemLanguage(){
        const code=GLib.get_language_names()[0].toLowerCase().replaceAll('_','-').split(/[.@]/)[0];
        if(/^zh-(hant|tw|hk|mo)(-|$)/.test(code))return 'zh-TW';
        return /^zh(-|$)/.test(code)?'zh-CN':'en';
    }
    _tr(cn,tw,en){return this._language==='zh-CN'?cn:this._language==='zh-TW'?tw:en;}
    _on(a,s,cb){this._signals.push([a,a.connect(s,cb)]);}
    _turn(view,direction){
        if(!view||view!==this._shown||view!==this._latest||!(this._paging&direction)||!this._usable())return;
        this._closeMenu();
        this._press=this._pagePress=0;
        this._send('Turn',new GLib.Variant('(uu)',[view,direction]));
    }
    _scroll(e){
        const d=e.get_scroll_direction(),D=Clutter.ScrollDirection;
        if(!this._paging||this._menu)return Clutter.EVENT_STOP;
        let dy=d===D.UP?-1:d===D.DOWN?1:0;
        if(d===D.SMOOTH){
            const [x,y]=e.get_scroll_delta(),now=GLib.get_monotonic_time();
            if(!y||Math.abs(x)>Math.abs(y))return Clutter.EVENT_STOP;
            if(!this._wheelTime||now-this._wheelTime>250000||this._wheel*y<0)this._wheel=0;
            this._wheelTime=now;
            this._wheel+=y;
            if(Math.abs(this._wheel)<1)return Clutter.EVENT_STOP;
            dy=this._wheel;
            this._wheel=0;
        }
        if(dy)this._turn(this._shown,dy<0?1:2);
        return Clutter.EVENT_STOP;
    }
    _send(method,args=null){
        if(!this._owner)return;
        this._bus.call(this._owner,'/org/fcitx/Fcitx5/InkFlow',iface,method,args,null,
            Gio.DBusCallFlags.NO_AUTO_START,500,null,(b,res)=>{try{b.call_finish(res);}catch{}});
    }
    _row(x,y){
        const spans=this._bands??[];
        for(let i=spans.length-1;i>=0;--i){
            const [l,t,r,b,id]=spans[i];
            if(l<=x&&x<r&&t<=y&&y<b)return id;
        }
        return -1;
    }
    _usable(){
        return this._alive&&!Main.sessionMode.isLocked&&!Main.overview.visible&&
            this._win&&this._win===global.display.focus_window&&this._win.has_focus()&&!global.stage.key_focus;
    }
    _unhookWindow(){
        for(const [o,i] of this._windowSignals)o.disconnect(i);
        this._windowSignals=[];this._win=null;this._lastCaret=null;
    }
    _closeMenu(){
        if(!this._menu)return;
        Main.layoutManager.removeChrome(this._menu);
        this._menu.destroy();
        this._menu=null;
    }
    // Do not grab the keyboard or transfer focus to Shell. Reject old view IDs
    // both here and at the plugin, then translate visible rows inside Rust.
    _manage(view,row,x,y){
        const flags=this._actions?.[row]??0;
        if(!flags||!this._workArea)return;
        const menu=new St.BoxLayout({name:'inkflow-menu',orientation:Clutter.Orientation.VERTICAL,
            reactive:true,can_focus:false,style:'padding: 5px; border: 1px solid #adcfc2; border-radius: 12px; background-color: #fcfffd; spacing: 1px;'});
        this._menu=menu;
        const button=(text,action,danger=false)=>{
            const b=new St.Button({label:text,can_focus:false,reactive:true,track_hover:true});
            const color= danger?'#a63227':'#17483e';
            const paint=()=>b.set_style('font-size: 14px; padding: 7px 10px; border-radius: 7px; color: '+color+'; background-color: '+(b.hover?'#e0f2ea':'transparent')+';');
            b.connect('notify::hover',paint);paint();
            b.connect('clicked',()=>{
                if(danger && b.label===text){b.label=this._tr('再次点击确认移除','再次點擊確認移除','Click again to remove');return;}
                this._closeMenu();
                if(action && this._shown===view && this._latest===view && this._usable())
                    this._send('Manage',new GLib.Variant('(uuu)',[view,row,action]));
            });
            menu.add_child(b);
        };
        // Operation codes from core/input.h. Fixed slots use 274..278.
        if(flags&1){
            button(this._tr('置顶候选','置頂候選','Pin to top'),271);
            if(flags&4)button(this._tr('取消固定','取消固定','Unpin'),273);
            else if(row<5)button(this._tr('固定在第 ','固定在第 ','Pin at position ')+(row+1)+this._tr(' 位',' 位',''),274+row);
        }
        if(flags&8){button(this._tr('只取首字','只取首字','First character'),279);button(this._tr('只取末字','只取末字','Last character'),280);}
        if(flags&2)button(this._tr('移除候选','移除候選','Remove candidate'),272,true);
        button(this._tr('关闭','關閉','Close'),0);
        Main.layoutManager.addChrome(menu,{affectsStruts:false,trackFullscreen:false});
        const width=this._language==='en'?215:178;
        menu.set_width(width);
        const height=menu.get_preferred_height(width)[1];
        const area=this._workArea;
        const above=this._panel.y-height-5;
        const below=this._panel.y+this._height+5;
        menu.set_position(Math.round(Math.max(area.x,Math.min(x-20,area.x+area.width-width))),
            Math.round(below+height<=area.y+area.height?below:Math.max(area.y,above)));
    }
    // Only cached decoration survives the commit. No text, menu, pager or hit boxes.
    _finish(){
        const frames=this._commit&&this._commit===this._shown&&this._shown===this._latest&&
            this._usable()&&this._finishFrames;
        const win=this._win,x=this._panel.x+this._width-74,y=this._panel.y;
        this._hide();
        if(!frames?.length)return;
        const panel=this._panel;
        panel.set_position(x,y);
        panel.set_size(64,64);
        panel.set_content(frames[0]);
        panel.show();
        const start=GLib.get_monotonic_time();
        this._finishTimer=GLib.timeout_add(GLib.PRIORITY_DEFAULT,65,()=>{
            const i=Math.floor((GLib.get_monotonic_time()-start)/65000);
            if(i>=frames.length||global.display.focus_window!==win||!win.has_focus()||global.stage.key_focus){
                this._finishTimer=0;
                this._hide();
                return GLib.SOURCE_REMOVE;
            }
            panel.set_content(frames[i]);
            return GLib.SOURCE_CONTINUE;
        });
    }
    _hide(){
        if(this._finishTimer){GLib.Source.remove(this._finishTimer);this._finishTimer=0;}
        this._commit=0;this._finishFrames=null;
        this._closeMenu();
        this._pager.hide();
        this._paging=this._wheelTime=this._pagePress=0;
        this._serial++;this._latest=this._shown=this._press=0;
        this._unhookWindow();
        this._anchor=null;this._bands=null;this._body=null;
        if(this._panel){this._panel.hide();this._panel.boxes=[];this._panel.set_content(null);}
    }
    _reset(){
        this._hide();
        this._cancel?.cancel();this._cancel=null;
        if(this._input&&!this._input.has_pending())this._input.close(null);
        this._input=null;this._pending=0;this._pool=null;
    }
    _window(){
        const w=global.display.focus_window;
        guard(w,'no focus window');
        if(w!==this._win){
            this._unhookWindow();this._win=w;
            for(const signal of ['position-changed','size-changed'])this._windowSignals.push([w,w.connect(signal,()=>{
                if(this._shown&&this._anchor){
                    try{this._position(this._width);}catch{this._hide();}
                }
            })]);
        }
        guard(this._usable(),'focus unavailable');
    }
    _position(width){
        const [x,y,w,h,scale,rel,frontend]=this._anchor;
        const win=this._win,actor=win?.get_compositor_private();
        guard(actor&&h>0&&this._usable(),'missing anchor');
        const mode=rel?(frontend==='ibus'?'ibus-relative':'fcitx-relative-v2'):'absolute-protocol';
        const r=stageRect({mode,rect:{x,y,width:w,height:h},scale},{
            matched:true,actor,shellScale:St.ThemeContext.get_for_stage(global.stage).scale_factor,
            resourceScale:actor.get_resource_scale(),toStage:rect=>{
                const v=win.protocol_to_stage_rect(new Mtk.Rectangle({
                    x:Math.round(rect.x),y:Math.round(rect.y),width:Math.round(rect.width),height:Math.round(rect.height)
                }));
                return {x:v.x,y:v.y,width:v.width,height:v.height};
            }});
        guard(r,'invalid rect');
        const monitor=global.display.get_monitor_index_for_rect(new Mtk.Rectangle({
            x:Math.round(r.x),y:Math.round(r.y),width:1,height:Math.max(1,Math.round(r.height))}));
        guard(monitor>=0,'no display');
        const box=Main.layoutManager.getWorkAreaForMonitor(monitor);
        this._workArea=box;
        const beside=this._paging&&width+pagerGap+pagerWidth<=box.width;
        const extra=this._paging&&!beside?pagerHeight+pagerGap:0;
        const size={width:width+(beside?pagerGap+pagerWidth:0),height:this._height+extra};
        let caret=r,p=place(r,box,size,3);
        const now=GLib.get_monotonic_time(),last=this._lastCaret;
        // GTK can report a caret outside the monitor for one frame while a
        // long preedit scrolls. Reuse only the same window, monitor and line.
        // An invalid report must never renew the grace period.
        if(p)this._lastCaret={r,monitor,now};
        else if(this._shown&&last&&monitor===last.monitor&&now-last.now<180000&&
            Math.abs(last.r.y-r.y)<=r.height&&Math.abs(last.r.x-r.x)<=box.width&&
            (r.x>=box.x+box.width||r.x+r.width<box.x)){
            caret=last.r;
            p=place(caret,box,size,3);
            if(p)debug('using recent caret');
        }
        guard(p,'no room');
        if(this._center)p.x=Math.max(box.x,Math.min(caret.x-Math.round(width/2),box.x+box.width-size.width));
        // Compare in the same pixel grid we use for placement. Repeated
        // fractional caret reports must not cancel a press on a stationary tile.
        const px=Math.round(p.x),py=Math.round(p.y)+(p.side==='above'?extra:0);
        if(this._paging){
            const bx=beside?px+width+pagerGap:px+width-pagerWidth;
            const by=beside?py+Math.round((this._height-pagerHeight)/2):
                p.side==='above'?py-extra:py+this._height+pagerGap;
            if(this._pager.x!==bx||this._pager.y!==by)this._pagePress=0;
            this._pager.set_position(bx,by);
        }
        if(this._panel.x!==px||this._panel.y!==py){
            this._press=0;
            this._panel.set_position(px,py);
        }
    }
    _receive(sender,m,args,inv){
        const done=()=>inv.return_value(new GLib.Variant('()',[]));
        const error=e=>{debug(String(e));inv.return_dbus_error(iface+'.Unavailable','Panel unavailable');};
        if(!this._alive||!this._owner||sender!==this._owner){error('sender');return;}
        try{
            const a=args.deepUnpack();
            if(m==='Bind'){
                this._reset();
                const list=inv.get_message().get_unix_fd_list();
                guard(list?.get_length()===1&&a[0]===0,'FD count');
                const fd=list.get(0);
                try{this._input=Gio.File.new_for_path('/proc/self/fd/'+fd).read(null);}
                finally{GLib.close(fd);}
                guard(this._input.can_seek()&&this._input.query_info('standard::size',null).get_size()===slotSize*3,'pool size');
                this._cancel=new Gio.Cancellable();this._pool={};debug('bind');done();return;
            }
            if(m==='Release'){this._reset();done();return;}
            if(m==='Commit'){this._commit=a[0];done();return;}
            if(m==='Hide'){this._finish();done();return;}
            guard(this._pool,'no pool');
            if(m==='Move'){
                if(a[0]===this._latest&&this._usable()){
                    this._anchor=a.slice(1);
                    if(this._shown===this._latest)this._position(this._width);
                }
                done();return;
            }
            const [seq,slot,width,body,...anchor]=a;
            guard(m==='Present'&&!this._pending&&slot<3&&width>0&&width<=1152&&body.length<31000,'bad frame');
            if(this._finishTimer)this._hide();
            this._window();this._anchor=anchor;
            const {bands,h:H,center,actions,paging=0,finish}=JSON.parse(body);
            guard(Number.isInteger(paging)&&paging>=0&&paging<=3,'paging');
            guard(Number.isInteger(H)&&H>=32&&H<=384&&typeof center==='boolean','size');
            guard(Array.isArray(bands)&&bands.length<=1200&&bands.length,'bands');
            const boxes=bands.map(([l,t,r,b,id])=>{
                guard([l,t,r,b,id].every(Number.isInteger)&&id>=0&&id<9&&l>=0&&t>=0&&r>l&&b>t&&r<=width&&b<=H,'bounds');
                return Clutter.ActorBox.new(l,t,r,b);
            });
            const epoch=this._serial,pool=this._pool;
            const bytes=width*H*4,frameBytes=64*64*4;
            let extra=0;
            if(finish){
                guard(Array.isArray(finish)&&finish.length===2&&finish.every(Number.isSafeInteger)&&
                    finish[0]>=0&&finish[1]>=1&&finish[1]<=8&&bytes+4+finish[1]*frameBytes<=slotSize,'finish');
                if(pool.generation!==finish[0]||pool.frames?.length!==finish[1])extra=finish[1]*frameBytes;
            }
            // Animation may move a tile between press and release. A changed
            // view invalidates the click; moving within the same row is fine.
            if(seq!==this._shown){this._press=0;this._closeMenu();}
            this._latest=seq;this._pending=seq;
            this._input.seek(slotSize*slot,GLib.SeekType.SET,null);
            this._input.read_bytes_async(bytes+4+extra,GLib.PRIORITY_DEFAULT,this._cancel,(stream,res)=>{
                try{
                    const data=stream.read_bytes_finish(res);
                    if(pool!==this._pool||epoch!==this._serial||!this._alive){done();return;}
                    guard(this._usable()&&data.get_size()===bytes+4+extra,'short read');
                    const marker=GLib.Bytes.new_from_bytes(data,bytes,4).get_data();
                    guard(seq===marker[0]+marker[1]*256+marker[2]*65536+marker[3]*16777216,'generation');
                    const image=St.ImageContent.new_with_preferred_size(width,H);
                    const gpu=global.stage.get_context().get_backend().get_cogl_context();
                    guard(image.set_bytes(gpu,GLib.Bytes.new_from_bytes(data,0,bytes),Cogl.PixelFormat.RGBA_8888_PRE,width,H,width*4),'upload');
                    if(extra){
                        const frames=[];
                        for(let offset=0;offset<extra;offset+=frameBytes){
                            const content=St.ImageContent.new_with_preferred_size(64,64);
                            const rgba=GLib.Bytes.new_from_bytes(data,bytes+4+offset,frameBytes);
                            guard(content.set_bytes(gpu,rgba,Cogl.PixelFormat.RGBA_8888_PRE,64,64,256),'finish upload');
                            frames.push(content);
                        }
                        pool.frames=frames;pool.generation=finish[0];
                    }
                    this._finishFrames=finish&&width>=74&&H>=64?pool.frames:null;
                    this._height=H; this._center=center; this._body=body;
                    if(this._paging!==paging){
                        this._paging=paging;
                        this._arrows.forEach((b,i)=>{
                            b.reactive=!!(paging&(1<<i));
                            b.opacity=b.reactive?255:85;
                        });
                    }
                    this._position(width);
                    this._panel.set_size(width,H);this._panel.set_content(image);
                    this._panel.boxes=boxes;this._bands=bands;
                    if(trace)this._panel.testFrame={seq,bands};
                    this._panel.show();this._panel.queue_redraw();
                    this._pager.visible=!!paging;
                    this._actions=actions;this._shown=seq;this._width=width;
                    debug('shown '+seq+' '+width+' at '+this._panel.x+','+this._panel.y);
                    done();
                }catch(e){if(this._pool===pool)this._hide();error(e);}
                finally{if(this._pool===pool)this._pending=0;else stream.close(null);}
            });
        }catch(e){this._hide();error(e);}
    }
    disable(){
        this._alive=false;this._send('Disconnected');this._reset();
        this._localeMonitor?.cancel();
        if(this._watch)Gio.bus_unwatch_name(this._watch);
        if(this._key)this._bus.unregister_object(this._key);
        for(const [obj,id] of this._signals)obj.disconnect(id);
        this._signals=[];this._owner=null;
        Main.layoutManager.removeChrome(this._pager);this._pager.destroy();
        if(this._panel){Main.layoutManager.removeChrome(this._panel);this._panel?.destroy();}this._panel=null;
    }
}
