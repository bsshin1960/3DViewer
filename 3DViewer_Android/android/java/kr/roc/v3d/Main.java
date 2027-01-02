package kr.roc.v3d;
import android.app.*; import android.content.*; import android.content.pm.PackageManager; import android.database.Cursor; import android.net.Uri; import android.os.Build; import android.os.Bundle; import android.os.Environment; import android.provider.OpenableColumns; import android.provider.Settings; import android.text.InputType; import android.view.*; import android.widget.*; import java.io.*; import java.util.*;
/** 파일 고르기·저장·한글 입력창만 맡고 나머지는 모두 네이티브 코드가 처리한다. */
public class Main extends NativeActivity {
  static { System.loadLibrary("v3d_app"); }
  static native void nFile(String name, String path); static native void nMsg(String text, boolean err); static native void nText(long id, String text); static native void nInset(float l, float t, float r, float b); static native void nScan(String json, boolean perm);
  /** 저장할 내용이 잠시 머무는 곳. 저장 창이 떠 있는 동안 앱이 메모리에서 내려가도 이어서 저장할 수 있게 자리를 고정한다. */
  private File out() { return new File(getFilesDir(), "out.tmp"); }
  private static boolean swept;
  /** 앱이 갑자기 꺼졌을 때 남은 큰 임시 파일을 치운다. */
  private void sweep() { if (swept) return; swept = true; File[] a = getCacheDir().listFiles(); if (a != null) for (File f : a) if (f.getName().startsWith("v3d_in")) f.delete(); }
  /** 휴대폰이 알려 주는 영어 오류를 쉬운 말로 바꾼다. */
  private static String why(Exception e) { String m = String.valueOf(e.getMessage()); if (e instanceof SecurityException) return "이 파일을 볼 권한이 없습니다. 앱의 '열기'로 파일을 직접 골라 주세요."; if (m.contains("ENOSPC") || m.contains("No space")) return "휴대폰 저장 공간이 부족합니다."; if (e instanceof FileNotFoundException) return "파일이 없거나 옮겨졌습니다."; return m; }
  private String name(Uri u, String def) { try (Cursor c = getContentResolver().query(u, null, null, null, null)) { if (c != null && c.moveToFirst()) { int k = c.getColumnIndex(OpenableColumns.DISPLAY_NAME); if (k >= 0 && c.getString(k) != null) return c.getString(k); } } catch (Exception e) { if (u.getLastPathSegment() != null) return u.getLastPathSegment(); } return def; }
  /** 네이티브 화면 엔진은 스스로 끝나지 않아 기본 onDestroy를 부르면 앱이 굳는다. 프로세스를 끝내고, 화면을 다시 만드는 중이면 새로 띄운다. */
  @Override protected void onDestroy() { if (isChangingConfigurations()) { Intent i = new Intent(this, Restart.class); i.putExtra("pid", android.os.Process.myPid()); i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_NO_ANIMATION); Uri u = last; if (u != null) { i.setDataAndType(u, "application/pdf"); i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION); } try { startActivity(i); Thread.sleep(3000); } catch (Exception e) { try { i.setData(null); i.setFlags(Intent.FLAG_ACTIVITY_NEW_TASK); startActivity(i); Thread.sleep(3000); } catch (Exception x) { } } } android.os.Process.killProcess(android.os.Process.myPid()); }
  private Uri last;
  @Override protected void onCreate(Bundle b) { sweep(); super.onCreate(b); if (android.os.Build.VERSION.SDK_INT >= 28) { WindowManager.LayoutParams p = getWindow().getAttributes(); p.layoutInDisplayCutoutMode = android.os.Build.VERSION.SDK_INT >= 30 ? WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS : WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES; getWindow().setAttributes(p); } getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING); getWindow().getDecorView().setOnApplyWindowInsetsListener((v, w) -> { float d = getResources().getDisplayMetrics().density; int l, t, r, m;
    if (android.os.Build.VERSION.SDK_INT >= 30) { android.graphics.Insets i = w.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout()); l = i.left; t = i.top; r = i.right; m = i.bottom; } else { l = w.getSystemWindowInsetLeft(); t = w.getSystemWindowInsetTop(); r = w.getSystemWindowInsetRight(); m = w.getSystemWindowInsetBottom(); }
    // 화면 전체를 쓰지 않는 기기에서는 이미 줄어든 만큼 빼 준다
    nInset(l / d, t / d, r / d, m / d); return v.onApplyWindowInsets(w); }); if (b == null) take(getIntent()); }
  @Override protected void onNewIntent(Intent i) { super.onNewIntent(i); take(i); }
  private boolean lastPerm = false;
  @Override protected void onResume() { super.onResume(); boolean p = hasPerm(); if (p && !lastPerm) scan(); lastPerm = p; }
  public boolean hasPerm() {
    if (Build.VERSION.SDK_INT >= 30) return Environment.isExternalStorageManager();
    return checkSelfPermission(android.Manifest.permission.READ_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED;
  }
  public void reqPerm() {
    runOnUiThread(() -> {
      if (Build.VERSION.SDK_INT >= 30) {
        try {
          Intent i = new Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:" + getPackageName()));
          startActivity(i);
        } catch (Exception e) {
          try { startActivity(new Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION)); } catch (Exception x) { nMsg("권한 설정 화면을 열지 못했습니다.", true); }
        }
      } else {
        requestPermissions(new String[]{android.Manifest.permission.READ_EXTERNAL_STORAGE}, 101);
      }
    });
  }
  @Override public void onRequestPermissionsResult(int rc, String[] ps, int[] gr) { super.onRequestPermissionsResult(rc, ps, gr); if (rc == 101) scan(); }
  private static String jesc(String s) {
    StringBuilder b = new StringBuilder(s.length() + 8);
    for (int i = 0; i < s.length(); i++) {
      char c = s.charAt(i);
      if (c == '\\' || c == '"') { b.append('\\').append(c); }
      else if (c < 0x20) { b.append(' '); }
      else b.append(c);
    }
    return b.toString();
  }
  private static boolean hasBytes(byte[] buf, int len, byte[] pat) {
    outer: for (int i = 0; i <= len - pat.length; i++) {
      for (int j = 0; j < pat.length; j++) if (buf[i + j] != pat[j]) continue outer;
      return true;
    }
    return false;
  }
  private static final byte[][] PDF3D = { "/Subtype/3D".getBytes(), "/Subtype /3D".getBytes(), "/Subtype/U3D".getBytes(), "/Subtype /U3D".getBytes(), "/Subtype/PRC".getBytes(), "/Subtype /PRC".getBytes(), "/3DStream".getBytes(), "/3DView".getBytes() };
  /** PDF 파일 안에 3D 모델(/3D, /U3D, /PRC)이 들어 있는지 빠르게 확인한다. */
  private static boolean is3dPdf(File f) {
    long sz = f.length();
    if (sz < 256 || sz > 250_000_000L) return false;
    byte[] buf = new byte[65536];
    try (RandomAccessFile r = new RandomAccessFile(f, "r")) {
      int n = r.read(buf, 0, Math.min(buf.length, (int) sz));
      if (n < 5 || buf[0] != '%' || buf[1] != 'P' || buf[2] != 'D' || buf[3] != 'F') return false;
      for (byte[] p : PDF3D) if (hasBytes(buf, n, p)) return true;
      long pos = Math.max(0, sz - 131072);
      if (pos > n - 16) {
        r.seek(pos);
        while (true) {
          int k = r.read(buf);
          if (k <= 0) break;
          for (byte[] p : PDF3D) if (hasBytes(buf, k, p)) return true;
        }
      }
      if (sz <= 8_000_000L) {
        r.seek(n);
        long left = Math.max(0, pos - n);
        while (left > 0) {
          int k = r.read(buf, 0, (int) Math.min(buf.length, left));
          if (k <= 0) break;
          for (byte[] p : PDF3D) if (hasBytes(buf, k, p)) return true;
          left -= k;
        }
      }
    } catch (Exception e) { return false; }
    return false;
  }
  private static String extKind(String lo) {
    if (lo.endsWith(".stp") || lo.endsWith(".step")) return "STP";
    if (lo.endsWith(".stl")) return "STL";
    if (lo.endsWith(".glb") || lo.endsWith(".gltf")) return "GLB";
    if (lo.endsWith(".obj")) return "OBJ";
    if (lo.endsWith(".u3d")) return "U3D";
    if (lo.endsWith(".prc")) return "PRC";
    if (lo.endsWith(".pdf")) return "3DPDF";
    return null;
  }
  public void scan() {
    boolean p = hasPerm();
    lastPerm = p;
    if (!p) { nScan("[]", false); return; }
    new Thread(() -> {
      List<File> found = new ArrayList<>();
      File root = Environment.getExternalStorageDirectory();
      Deque<File> q = new ArrayDeque<>();
      if (root != null && root.isDirectory()) q.add(root);
      String rootPath = root != null ? root.getAbsolutePath() : "";
      while (!q.isEmpty() && found.size() < 600) {
        File d = q.poll();
        File[] list = d.listFiles();
        if (list == null) continue;
        for (File f : list) {
          String nm = f.getName();
          if (nm.startsWith(".")) continue;
          if (f.isDirectory()) {
            String pth = f.getAbsolutePath();
            if (pth.endsWith("/Android/data") || pth.endsWith("/Android/obb") || pth.endsWith("/Android/media")) continue;
            q.add(f);
          } else if (f.isFile()) {
            String k = extKind(nm.toLowerCase(Locale.ROOT));
            if (k == null) continue;
            if ("3DPDF".equals(k) && !is3dPdf(f)) continue;
            found.add(f);
          }
        }
      }
      found.sort((a, b) -> Long.compare(b.lastModified(), a.lastModified()));
      StringBuilder sb = new StringBuilder("[");
      for (int i = 0; i < found.size(); i++) {
        File f = found.get(i);
        String k = extKind(f.getName().toLowerCase(Locale.ROOT));
        String par = f.getParent() != null ? f.getParent() : "";
        if (par.startsWith(rootPath)) par = par.substring(rootPath.length());
        if (par.startsWith("/")) par = par.substring(1);
        if (par.isEmpty()) par = "내장 저장공간";
        if (i > 0) sb.append(',');
        sb.append("{\"name\":\"").append(jesc(f.getName()))
          .append("\",\"path\":\"").append(jesc(f.getAbsolutePath()))
          .append("\",\"dir\":\"").append(jesc(par))
          .append("\",\"ext\":\"").append(k)
          .append("\",\"size\":").append(f.length())
          .append(",\"mtime\":").append(f.lastModified() / 1000L).append('}');
      }
      sb.append(']');
      nScan(sb.toString(), true);
    }).start();
  }
  public void back() { runOnUiThread(() -> moveTaskToBack(true)); }
  private void take(Intent i) { if (i == null || (i.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return; Uri u = i.getData(); if (u == null && Intent.ACTION_SEND.equals(i.getAction())) u = i.getParcelableExtra(Intent.EXTRA_STREAM); if (u != null) read(u); }
  private void read(final Uri u) { last = u; new Thread(() -> { try { String n = name(u, "모델.pdf"); File f = File.createTempFile("v3d_in", ".bin", getCacheDir()); try (InputStream in = getContentResolver().openInputStream(u); OutputStream o = new FileOutputStream(f)) { copy(in, o); } nFile(n, f.getPath()); } catch (Exception e) { nMsg("파일을 열지 못했습니다: " + why(e), true); } }).start(); }
  private static void copy(InputStream in, OutputStream o) throws IOException { byte[] b = new byte[1 << 16]; int n; while ((n = in.read(b)) > 0) o.write(b, 0, n); }
  public void pick() { runOnUiThread(() -> { Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT); i.addCategory(Intent.CATEGORY_OPENABLE); i.setType("*/*"); try { startActivityForResult(i, 1); } catch (Exception e) { nMsg("파일 앱을 열지 못했습니다.", true); } }); }
  /** 저장 창은 파일 종류와 확장자가 다르면 .json이나 .txt를 덧붙인다. 휴대폰이 아는 확장자만 종류를 알려 주고, 모르는 것은 그대로 둔다. */
  private static String kind(String name) { String m = android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substring(name.lastIndexOf('.') + 1).toLowerCase()); return m == null ? "application/octet-stream" : m; }
  public void save(String name, String mime, String from) { runOnUiThread(() -> { Intent i = new Intent(Intent.ACTION_CREATE_DOCUMENT); i.addCategory(Intent.CATEGORY_OPENABLE); i.setType(kind(name)); i.putExtra(Intent.EXTRA_TITLE, name); try { startActivityForResult(i, 2); } catch (Exception e) { nMsg("저장할 곳을 고르지 못했습니다.", true); } }); }
  @Override protected void onActivityResult(int q, int r, Intent d) { super.onActivityResult(q, r, d); final Uri u = d == null ? null : d.getData(); final File f = out(); if (r != RESULT_OK || u == null) { if (q == 2) f.delete(); return; } if (q == 1) read(u); else if (q == 2) { if (!f.exists()) { nMsg("저장할 내용이 없습니다. 다시 저장해 주세요.", true); return; } new Thread(() -> { try (InputStream in = new FileInputStream(f); OutputStream o = getContentResolver().openOutputStream(u, "wt")) { copy(in, o); nMsg(name(u, "고른 위치"), false); } catch (Exception e) { nMsg("저장하지 못했습니다: " + why(e), true); } f.delete(); }).start(); } }
  public void ask(long id, String title, String text, boolean multi) { runOnUiThread(() -> { EditText e = new EditText(this); e.setText(text); e.setSelection(e.length()); e.setInputType(InputType.TYPE_CLASS_TEXT | (multi ? InputType.TYPE_TEXT_FLAG_MULTI_LINE : 0)); if (multi) { e.setMinLines(3); e.setGravity(Gravity.TOP); } FrameLayout f = new FrameLayout(this); int p = (int) (20 * getResources().getDisplayMetrics().density); f.setPadding(p, p / 2, p, 0); f.addView(e); AlertDialog a = new AlertDialog.Builder(this).setTitle(title).setView(f).setPositiveButton("확인", (x, y) -> nText(id, e.getText().toString())).setNegativeButton("취소", null).create(); a.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE); a.show(); e.requestFocus(); }); }
  public void full(boolean on) { runOnUiThread(() -> { if (android.os.Build.VERSION.SDK_INT >= 30) { WindowInsetsController c = getWindow().getInsetsController(); if (c != null) { c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE); if (on) c.hide(WindowInsets.Type.systemBars()); else c.show(WindowInsets.Type.systemBars()); return; } } getWindow().getDecorView().setSystemUiVisibility(on ? View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY : 0); }); }
  /** 다른 프로세스에서 잠깐 떠서 이전 프로세스를 끝내고 뷰어를 새로 띄운다. */
  public static class Restart extends Activity { @Override protected void onCreate(Bundle b) { super.onCreate(b); int p = getIntent().getIntExtra("pid", 0); if (p > 0) android.os.Process.killProcess(p); final Uri u = getIntent().getData();
    // 이전 화면이 완전히 치워진 뒤에 띄운다
    new android.os.Handler(getMainLooper()).postDelayed(() -> { Intent i = new Intent(this, Main.class); i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK); if (u != null) { i.setAction(Intent.ACTION_VIEW); i.setDataAndType(u, "application/pdf"); i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION); } try { startActivity(i); } catch (Exception e) { i.setData(null); i.setFlags(Intent.FLAG_ACTIVITY_NEW_TASK); startActivity(i); } finish(); }, 500); } }
}
