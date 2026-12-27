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
const trace=GLib.getenv('INKFLOW_PRIVATE_TEST')==='yes';
const debug=s=>{if(trace)console.log('InkFlowPanel '+s);};
const input=t=>[...t].map(k=>`<arg type="${k}" direction="in"/>`).join('');
const xml=`<node><interface name="${iface}">
<method name="Bind">${input('h')}</method>
<method name="Present">${input('uuusiiiidbs')}</method>
<method name="Move">${input('uiiiidbs')}</method>
<method name="Hide"/></interface></node>`;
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
        this._on(this._panel,'button-press-event',(a,e)=>{
            const [ok,x,y]=a.transform_stage_point(...e.get_coords());
            this._down=ok?this._row(x,y):-1;
            this._press=e.get_button()===1&&this._shown===this._latest&&this._usable()?this._shown:0;
            return Clutter.EVENT_STOP;
        });
        this._on(this._panel,'button-release-event',(a,e)=>{
            const p=this._press;this._press=0;
            if(p&&p===this._latest&&this._shown===p&&this._usable()&&e.get_button()===1){
                const [ok,x,y]=a.transform_stage_point(...e.get_coords());
                if(ok&&this._bands?.some(([l,t,r,b])=>l<=x&&x<r&&t<=y&&y<b)){
                    const down=this._down;
                    if(down>=0&&down===this._row(x,y)){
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
    _on(a,s,cb){this._signals.push([a,a.connect(s,cb)]);}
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
        this._windowSignals=[];this._win=null;
    }
    _hide(){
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
        const p=place(r,box,{width,height:this._height},3);
        guard(p,'no room');
        if(this._center)p.x=Math.max(box.x,Math.min(r.x-Math.round(width/2),box.x+box.width-width));
        if(this._panel.x!==p.x||this._panel.y!==p.y)this._press=0;
        this._panel.set_position(Math.round(p.x),Math.round(p.y));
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
            if(m==='Hide'){this._hide();done();return;}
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
            this._window();this._anchor=anchor;
            const {bands,h:H,center}=JSON.parse(body);
            guard(Number.isInteger(H)&&H>=32&&H<=384&&typeof center==='boolean','size');
            guard(Array.isArray(bands)&&bands.length<=1200&&bands.length,'bands');
            const boxes=bands.map(([l,t,r,b,id])=>{
                guard([l,t,r,b,id].every(Number.isInteger)&&id>=0&&id<5&&l>=0&&t>=0&&r>l&&b>t&&r<=width&&b<=H,'bounds');
                return Clutter.ActorBox.new(l,t,r,b);
            });
            const epoch=this._serial,pool=this._pool;
            const bytes=width*H*4;
            // Animation may move a tile between press and release. A changed
            // view invalidates the click; moving within the same row is fine.
            if(seq!==this._shown)this._press=0;
            this._latest=seq;this._pending=seq;
            this._input.seek(slotSize*slot,GLib.SeekType.SET,null);
            this._input.read_bytes_async(bytes+4,GLib.PRIORITY_DEFAULT,this._cancel,(stream,res)=>{
                try{
                    const data=stream.read_bytes_finish(res);
                    if(pool!==this._pool||epoch!==this._serial||!this._alive){done();return;}
                    guard(this._usable()&&data.get_size()===bytes+4,'short read');
                    const marker=GLib.Bytes.new_from_bytes(data,bytes,4).get_data();
                    guard(seq===marker[0]+marker[1]*256+marker[2]*65536+marker[3]*16777216,'generation');
                    const image=St.ImageContent.new_with_preferred_size(width,H);
                    const gpu=global.stage.get_context().get_backend().get_cogl_context();
                    guard(image.set_bytes(gpu,GLib.Bytes.new_from_bytes(data,0,bytes),Cogl.PixelFormat.RGBA_8888_PRE,width,H,width*4),'upload');
                    this._height=H; this._center=center; this._body=body;
                    this._position(width);
                    this._panel.set_size(width,H);this._panel.set_content(image);
                    this._panel.boxes=boxes;this._bands=bands;
                    if(trace)this._panel.testFrame={seq,bands};
                    this._panel.show();this._panel.queue_redraw();
                    this._shown=seq;this._width=width;
                    debug('shown '+seq+' '+width+' at '+this._panel.x+','+this._panel.y);
                    done();
                }catch(e){if(this._pool===pool)this._hide();error(e);}
                finally{if(this._pool===pool)this._pending=0;else stream.close(null);}
            });
        }catch(e){this._hide();error(e);}
    }
    disable(){
        this._alive=false;this._send('Disconnected');this._reset();
        if(this._watch)Gio.bus_unwatch_name(this._watch);
        if(this._key)this._bus.unregister_object(this._key);
        for(const [obj,id] of this._signals)obj.disconnect(id);
        this._signals=[];this._owner=null;
        if(this._panel){Main.layoutManager.removeChrome(this._panel);this._panel?.destroy();}this._panel=null;
    }
}
