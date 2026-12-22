package app.lukon.lab.check;

import android.app.Activity;
import android.app.AlertDialog;
import android.app.Dialog;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Typeface;
import android.media.ExifInterface;
import android.graphics.drawable.GradientDrawable;
import android.net.ConnectivityManager;
import de.duecki.calibraw.CameraNetwork;
import android.net.Network;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.provider.Settings;
import android.util.Log;
import android.view.Gravity;
import android.view.GestureDetector;
import android.view.MotionEvent;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.ArrayList;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Standalone device check. Only private files created by this app are displayed. */
public final class CameraActivity extends Activity {
    static { System.loadLibrary("lukon_phone"); }
    private static native String camera(int command, String ip, String peer, String path);
    private static final int BG=0xff10141a, TEXT=0xfff1f5fa, MUTED=0xffadc0d3, BLUE=0xff98ceff;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private final ExecutorService decoder = Executors.newSingleThreadExecutor();
    private ConnectivityManager cm;
    private Network wifi, bound;
    private String address="", gateway="", activeIp="", last="";
    private boolean validated;
    private LinearLayout column;
    private TextView state, network, instructions, stats, detail, recent;
    private Button quick, secure, settings;
    private ImageView preview;
    private Dialog viewer;
    private ImageView fullPhoto;
    private File shown;
    private String selectedKey;
    private boolean deleting;
    private AlertDialog deletePrompt;
    private File inbox;
    private int generation;
    private int photoIndex;
    private int photoCount;
    private String libraryVersion="";
    private String protocol="";
    private boolean diagnostics;
    private String trace="";
    private String peer="";
    private long lostAt;
    private boolean visible;
    private final Runnable expire=()->stop("收片已暂停");

    private void record(String snapshot) {
        if(snapshot==null)return;
        String[] fields=snapshot.split("\\|",7);
        if(fields.length!=7 || fields[5].isEmpty() || fields[5].equals(trace))return;
        trace=fields[5];
        // Only fixed tokens from the library, never arguments or photo contents.
        byte[] text=(trace+"\n").getBytes(StandardCharsets.US_ASCII);
        decoder.execute(()->{
            try(FileOutputStream out=openFileOutput("session.txt",MODE_PRIVATE)){
                out.write(text);
            } catch(IOException ignored){Log.w("LukonCheck","Trace unavailable");}
        });
    }

    private int dp(int value) { return Math.round(value*getResources().getDisplayMetrics().density); }
    private void add(View v, int top, int h) {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1,h == 0 ? -2 : dp(h));
        lp.topMargin=dp(top);
        column.addView(v,lp);
    }
    private TextView label(String text, int size, int color, int top) {
        TextView v=new TextView(this);
        v.setTextSize(size); v.setTextColor(color); v.setText(text);
        v.setLineSpacing(dp(3),1); add(v,top,0);
        return v;
    }
    private Button button(String text, boolean primary, View.OnClickListener click) {
        Button b=new Button(this);
        GradientDrawable shape=new GradientDrawable();
        shape.setColor(primary ? BLUE : 0xff253140); shape.setCornerRadius(dp(14));
        b.setBackground(shape); b.setTextColor(primary ? BG : TEXT);
        b.setText(text); b.setTextSize(15); b.setAllCaps(false); b.setOnClickListener(click);
        add(b,10,50); return b;
    }
    @Override public void onCreate(Bundle saved) {
        super.onCreate(saved);
        cm=getSystemService(ConnectivityManager.class);
        inbox=new File(getFilesDir(),"inbox");
        ScrollView scroller = new ScrollView(this);
        scroller.setBackgroundColor(BG);
        scroller.setOnApplyWindowInsetsListener((v,w)->{
            android.graphics.Insets i=w.getInsets(WindowInsets.Type.systemBars()|WindowInsets.Type.displayCutout());
            v.setPadding(i.left,i.top,i.right,i.bottom); return w;
        });
        column=new LinearLayout(this); column.setOrientation(LinearLayout.VERTICAL);
        column.setPadding(dp(22),dp(18),dp(22),dp(26)); scroller.addView(column);
        setContentView(scroller);
        label("LUKON   /   LAB                                      Z50II",13,BLUE,0).setTypeface(Typeface.DEFAULT_BOLD);
        state=label("相机收片",28,TEXT,18); state.setTypeface(Typeface.DEFAULT_BOLD);
        network=label("",14,MUTED,5);
        instructions=label("",15,TEXT,15);
        quick=button("已连相机热点，开始收片",true,v->{if(bound!=null)stop("已停止"); else start(true);});
        secure=button("使用账号和口令",false,v->start(false));
        settings=button("打开 Wi-Fi 设置",false,v->startActivity(new Intent(Settings.ACTION_WIFI_SETTINGS)));
        stats=label("",18,BLUE,22);
        detail=label("",13,MUTED,4);
        detail.setOnClickListener(v->{
            diagnostics=!diagnostics;
            detail.setText(protocol.split("\n",2)[0]+(diagnostics ? "\n"+trace : ""));
        });
        preview=new ImageView(this); preview.setAdjustViewBounds(true); preview.setMaxHeight(dp(260));
        preview.setScaleType(ImageView.ScaleType.FIT_CENTER);
        add(preview,14,0);
        recent=label("",14,TEXT,5); recent.setGravity(Gravity.CENTER);
        attachGestures(preview);
        label("仅在可信相机热点使用。FTP 明文传输。快捷模式切到后台或掉线时最多保留 90 秒，结束请点停止收片。",12,MUTED,16);
        scan();
    }

    private void discover() {
        CameraNetwork link=CameraNetwork.find(cm);
        wifi=link==null?null:link.network;
        address=link==null?"":link.address;
        gateway=link==null?"":link.gateway;
        validated=link!=null&&link.validated;
    }
    private void start(boolean direct) {
        discover();
        if(wifi==null || (direct && (gateway.isEmpty() || validated))) return;
        if(!inbox.isDirectory() && !inbox.mkdirs()){state.setText("目录不可用");return;}
        // Direct AP listeners bind only the phone's local address and only accept
        // the selected gateway. A network-specific socket would die when the
        // camera briefly restarts its hotspot while retrying a saved profile.
        if(!direct && !cm.bindProcessToNetwork(wifi)){state.setText("请重新连接热点");return;}
        String result=camera(1,address,direct ? gateway : "",inbox.getAbsolutePath());
        if(result==null || result.startsWith("!")){
            cm.bindProcessToNetwork(null);state.setText("启动失败");detail.setText(result);return;
        }
        bound=wifi; activeIp=address; last="";trace="";
        peer=direct ? gateway : "";
        lostAt=0;
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        state.setText("等待 Z50II");
        instructions.setText("普通 FTP    ·    端口 2121    ·    PASV 开\n"+
                (direct ? "匿名登录    ·    主文件夹\n仅接收来自 "+gateway+" 的上传"
                        : "用户名   lukon    ·    主文件夹\n口令   "+result)+
                "\n开启自动上传，关闭上传后删除。");
        quick.setText("停止收片"); quick.setVisibility(View.VISIBLE);
        secure.setVisibility(View.GONE);settings.setVisibility(View.GONE);
        Log.i("LukonCheck",direct ? "START AP":"START login");
    }
    private void stop(String reason) {
        ui.removeCallbacks(expire);
        if(bound!=null) {
            record(camera(0,"","",""));
            camera(2,"","",""); cm.bindProcessToNetwork(null); bound=null;
            getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            Log.i("LukonCheck","STOP");
        }
        peer="";lostAt=0;
        if(!visible)ui.removeCallbacks(tick);
        state.setText(reason); instructions.setText("");quick.setText("已连相机热点，开始收片");
        settings.setVisibility(View.VISIBLE);
    }
    private final Runnable tick=new Runnable(){
        public void run(){
            discover();
            String label=wifi==null ? "未找到可用的 Wi-Fi" : "手机 Wi-Fi    "+address;
            if(!label.contentEquals(network.getText()))network.setText(label);
            if(bound!=null && !peer.isEmpty()){
                if(wifi==null || gateway.isEmpty()){
                    if(lostAt==0)lostAt=SystemClock.elapsedRealtime();
                    long seconds=(SystemClock.elapsedRealtime()-lostAt)/1000;
                    if(seconds>=90)stop("热点已断开");
                    else {
                        record(camera(0,"","",""));
                        state.setText("等待热点恢复  "+(90-seconds)+" s");
                        ui.postDelayed(this,300);
                        return;
                    }
                }else if(!peer.equals(gateway)||!activeIp.equals(address)||validated){
                    stop("网络已改变，收片已停止");
                }else if(lostAt!=0 || !bound.equals(wifi)){
                    bound=wifi;lostAt=0;last="";
                }
            }else if(bound!=null && (!bound.equals(wifi) || !activeIp.equals(address)))stop("热点已断开");
            if(bound==null) {
                boolean ap=wifi!=null&&!validated&&!gateway.isEmpty();
                quick.setVisibility(ap ? View.VISIBLE : View.GONE);
                secure.setVisibility(wifi==null ? View.GONE : View.VISIBLE);
                String help=ap ? "机身应在「连接到 FTP 服务器」向导中。确认已加入相机热点后，允许网关匿名上传。"
                        : "机身网络菜单 → 连接到 FTP 服务器 → 网络设定 → 创建配置文件 → 直接连接到计算机。手机加入相机热点。";
                if(!help.contentEquals(instructions.getText()))instructions.setText(help);
            } else {
                String s=camera(0,"","","");
                if(s==null || s.startsWith("!"))stop("请重新开启");
                else if(!s.equals(last)){
                    last=s;
                    record(s);
                    String[] a=s.split("\\|",7);
                    Log.i("LukonCheck","linked="+a[0]+" new="+a[1]+" repeat="+a[2]+" rejected="+a[3]);
                    if("true".equals(a[4]))stop("接收已结束");
                    else state.setText("true".equals(a[0])?"已连接，可以拍摄":"等待 Z50II");
                    protocol="本次 "+a[1]+"    重复 "+a[2]+"    拒收 "+a[3];
                    detail.setText(protocol+(diagnostics ? "\n"+trace : ""));
                    if(!libraryVersion.equals(a[1])){
                        libraryVersion=a[1];
                        // Follow arrivals only while looking at the newest photo in the inbox.
                        if(viewer==null && deletePrompt==null && photoIndex==0)selectedKey=null;
                        scan();
                    }
                }
            }
            if(visible||bound!=null)ui.postDelayed(this,750);
        }
    };
    private void step(int direction){
        if(photoCount<2 || deleting || deletePrompt!=null)return;
        selectedKey=null;
        photoIndex=Math.floorMod(photoIndex+direction,photoCount);
        scan();
    }
    // Let the ScrollView handle vertical motion. Commit at most one horizontal
    // step on release. Long presses and cancelled gestures must never also tap.
    // https://developer.android.com/develop/ui/views/touch-and-input/gestures/detector
    private void attachGestures(ImageView view){
        view.setOnClickListener(v->{
            if(viewer!=null)viewer.dismiss();
            else if(shown!=null && !deleting)openViewer();
        });
        view.setOnLongClickListener(v->{confirmDelete();return true;});
        class Touch extends GestureDetector.SimpleOnGestureListener implements View.OnTouchListener {
            final GestureDetector detector=new GestureDetector(CameraActivity.this,this);
            float x,y;
            boolean dragged,consumed;
            File target;
            Touch(){detector.setOnDoubleTapListener(null);}
            @Override public boolean onDown(MotionEvent e){
                target=shown; x=e.getX();y=e.getY();dragged=false;consumed=false;
                return true;
            }
            @Override public boolean onScroll(MotionEvent from,MotionEvent to,float dx,float dy){
                if(Math.abs(to.getX()-x)>Math.abs(to.getY()-y)*1.4f){
                    dragged=true;
                    view.getParent().requestDisallowInterceptTouchEvent(true);
                }
                return true;
            }
            @Override public boolean onSingleTapUp(MotionEvent e){
                if(!consumed && !dragged && target!=null && target.equals(shown))view.performClick();
                return true;
            }
            @Override public void onLongPress(MotionEvent e){
                if(!consumed && !dragged && target!=null && target.equals(shown)){
                    consumed=true;
                    view.performLongClick();
                }
            }
            @Override public boolean onTouch(View v,MotionEvent e){
                int action=e.getActionMasked();
                if(action==MotionEvent.ACTION_POINTER_DOWN || action==MotionEvent.ACTION_CANCEL)consumed=true;
                detector.onTouchEvent(e);
                if(action==MotionEvent.ACTION_UP && dragged && !consumed && target!=null && target.equals(shown)){
                    float dx=e.getX()-x,dy=e.getY()-y;
                    if(Math.abs(dx)>=dp(40) && Math.abs(dx)>Math.abs(dy)*1.4f)step(dx<0?1:-1);
                }
                return true;
            }
        }
        view.setOnTouchListener(new Touch());
    }
    private void openViewer(){
        // A dialog keeps the receiver's Activity alive and handles system Back.
        viewer=new Dialog(this,android.R.style.Theme_Material_NoActionBar_Fullscreen);
        fullPhoto=new ImageView(this);
        fullPhoto.setBackgroundColor(0xff000000);
        fullPhoto.setScaleType(ImageView.ScaleType.FIT_CENTER);
        fullPhoto.setImageDrawable(preview.getDrawable());
        fullPhoto.setContentDescription("全屏 · "+recent.getText());
        attachGestures(fullPhoto);
        viewer.setContentView(fullPhoto);
        viewer.setOnDismissListener(d->{viewer=null;fullPhoto=null;});
        viewer.show();
        Window w=viewer.getWindow();
        w.setLayout(-1,-1);
        w.setDecorFitsSystemWindows(false);
        // https://developer.android.com/develop/ui/views/layout/immersive
        WindowInsetsController bars=w.getInsetsController();
        if(bars!=null){
            bars.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            bars.hide(WindowInsets.Type.systemBars());
        }
    }
    private void confirmDelete(){
        if(shown==null || deleting || deletePrompt!=null)return;
        final File target=shown;
        final long size=target.length(),modified=target.lastModified();
        deletePrompt=new AlertDialog.Builder(this)
                .setTitle("删除手机副本？")
                .setMessage(target.getName()+"\n\n仅删除 Lukon 中这个文件。保留相机卡内原片和其他格式的副本。")
                .setNegativeButton("取消",null)
                .setPositiveButton("删除",(d,which)->{
                    deleting=true;
                    ++generation;
                    decoder.execute(()->{
                        boolean removed=inbox.equals(target.getParentFile()) && target.isFile()
                                && target.length()==size && target.lastModified()==modified && target.delete();
                        ui.post(()->{
                            if(isDestroyed())return;
                            deleting=false;
                            if(removed)shown=null;
                            Toast.makeText(this,removed?"已删除手机副本":"文件已变化或无法删除",Toast.LENGTH_SHORT).show();
                            scan();
                        });
                    });
                }).create();
        deletePrompt.setOnDismissListener(d->deletePrompt=null);
        deletePrompt.show();
        deletePrompt.getButton(AlertDialog.BUTTON_POSITIVE).setTextColor(0xffff8585);
    }
    private static Bitmap decode(File f, boolean nef){
        try{
            byte[] data=nef?NefPreview.read(f):null;
            if(nef && data==null)return new ExifInterface(f).getThumbnailBitmap();
            BitmapFactory.Options opts=new BitmapFactory.Options();
            opts.inJustDecodeBounds=true;
            if(nef)BitmapFactory.decodeByteArray(data,0,data.length,opts);
            else BitmapFactory.decodeFile(f.getPath(),opts);
            if(opts.outWidth<=0||opts.outHeight<=0)return null;
            opts.inJustDecodeBounds=false;
            opts.inSampleSize=1;
            while(Math.max(opts.outWidth,opts.outHeight)/opts.inSampleSize>1600)opts.inSampleSize*=2;
            return nef?BitmapFactory.decodeByteArray(data,0,data.length,opts)
                    :BitmapFactory.decodeFile(f.getPath(),opts);
        }catch(IOException|RuntimeException e){return null;}
    }
    private void scan(){
        if(deleting)return;
        int seq=++generation;
        int requested=photoIndex;
        String pinned=selectedKey;
        decoder.execute(()->{
            File[] files=inbox.listFiles();
            if(files==null)files=new File[0];
            Map<String,File> jpg=new HashMap<>(),raw=new HashMap<>();
            Map<String,Long> times=new HashMap<>();
            for(File f:files){
                String n=f.getName().toLowerCase(Locale.ROOT);
                if(n.startsWith(".")||!n.contains("."))continue;
                String key=n.substring(0,n.lastIndexOf('.'));
                if(n.endsWith(".nef"))raw.put(key,f);
                else if(n.endsWith(".jpg")||n.endsWith(".jpeg"))jpg.put(key,f);
                else continue;
                times.merge(key,f.lastModified(),Math::max);
            }
            ArrayList<String> keys=new ArrayList<>(times.keySet());
            keys.sort((a,b)->{int cmp=Long.compare(times.get(b),times.get(a));return cmp==0?b.compareTo(a):cmp;});
            int count=keys.size(), found=pinned==null?-1:keys.indexOf(pinned);
            int index=found>=0?found:Math.min(requested,Math.max(0,count-1));
            String key=count==0?"":keys.get(index);
            File file=jpg.getOrDefault(key,raw.get(key));
            boolean nef=file!=null&&!jpg.containsKey(key);
            String summary="JPEG  "+jpg.size()+"      NEF  "+raw.size()+"      配对  "+(jpg.size()+raw.size()-count);
            Bitmap bm=file==null?null:decode(file,nef);
            String stamp=file==null?"":file.getName()+"  ·  "+(bm==null?"预览不可用":nef?"NEF 内嵌预览":"JPEG")+
                    (count>1?"\n"+(index+1)+" / "+count+"    左右滑动切换":"");
            ui.post(()->{
                if(seq!=generation||isDestroyed())return;
                photoCount=count;photoIndex=index;
                shown=file;selectedKey=file==null?null:key;
                preview.setContentDescription(stamp);
                stats.setText(summary);recent.setText(stamp);preview.setImageBitmap(bm);
                if(viewer!=null){
                    if(file==null)viewer.dismiss();
                    else{
                        fullPhoto.setContentDescription("全屏 · "+stamp);
                        fullPhoto.setImageBitmap(bm);
                    }
                }
            });
        });
    }
    @Override protected void onStart(){
        super.onStart();visible=true;ui.removeCallbacks(expire);ui.removeCallbacks(tick);ui.post(tick);
    }
    @Override protected void onStop(){
        visible=false;
        if(!isFinishing() && !peer.isEmpty())ui.postDelayed(expire,90000);
        else stop("收片已暂停");
        super.onStop();
    }
    @Override protected void onDestroy(){
        if(deletePrompt!=null)deletePrompt.dismiss();
        if(viewer!=null)viewer.dismiss();
        ui.removeCallbacks(tick);stop("已停止");decoder.shutdownNow();super.onDestroy();
    }
}
