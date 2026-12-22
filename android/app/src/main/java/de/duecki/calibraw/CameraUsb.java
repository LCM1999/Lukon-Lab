package de.duecki.calibraw;

import android.app.Activity;
import android.app.PendingIntent;
import android.content.Intent;
import android.hardware.usb.UsbConstants;
import android.hardware.usb.UsbDevice;
import android.hardware.usb.UsbDeviceConnection;
import android.hardware.usb.UsbManager;
import android.mtp.MtpDevice;
import android.mtp.MtpObjectInfo;
import android.os.ParcelFileDescriptor;

import java.io.File;
import java.io.IOException;
import java.nio.file.FileAlreadyExistsException;
import java.util.ArrayList;
import java.util.List;
import java.util.Arrays;

/**
 * Android USB host, no delete or shutter operations.
 * https://developer.android.com/develop/connectivity/usb/host
 * https://developer.android.com/reference/android/mtp/MtpDevice
 * https://onlinemanual.nikonimglib.com/z50II/en/09-09-10.html
 */
final class CameraUsb {
    private final Activity activity;
    private Thread worker;
    private volatile boolean cancelled;
    private volatile String status = "idle";
    private volatile int received;
    private volatile int indexed;
    private volatile int scans;
    private volatile int retries;
    private volatile int duplicates;
    private volatile int conflicts;
    private volatile String stage = "idle";

    // Counters only. Do not put camera serials, filenames or image data in diagnostics.
    String diagnostics() {
        return stage + " objects=" + indexed + " scans=" + scans + " retries=" + retries
                + " duplicates=" + duplicates + " conflicts=" + conflicts;
    }

    CameraUsb(Activity activity) {
        this.activity = activity;
    }

    synchronized String command(int action, File folder) {
        if (action == 2) {
            cancelled = true;
            if (worker != null) worker.interrupt();
        } else if (action == 1) {
            if (worker != null) return "0|busy";
            if (folder == null || !folder.isDirectory()) return "0|folder";
            cancelled = false;
            received = 0;
            indexed = scans = retries = duplicates = conflicts = 0;
            stage = "detect";
            status = "opening";
            worker = new Thread(() -> run(folder), "Lukon USB");
            worker.start();
        }
        return received + "|" + status;
    }

    private static boolean camera(UsbDevice device) {
        for (int i = 0; i < device.getInterfaceCount(); i++) {
            if (device.getInterface(i).getInterfaceClass() == UsbConstants.USB_CLASS_STILL_IMAGE) {
                return true;
            }
        }
        return false;
    }

    private void run(File folder) {
        try {
            UsbManager manager = activity.getSystemService(UsbManager.class);
            if (manager == null) { status = "absent"; return; }
            UsbDevice device = null;
            for (UsbDevice candidate : manager.getDeviceList().values()) {
                if (!camera(candidate)) continue;
                if (device != null) { status = "multiple"; return; }
                device = candidate;
            }
            if (device == null) { status = "absent"; return; }
            if (!manager.hasPermission(device)) {
                stage = "permission";
                status = "permission";
                Intent intent = new Intent(activity.getPackageName() + ".CAMERA_GRANT")
                        .setPackage(activity.getPackageName());
                PendingIntent grant = PendingIntent.getBroadcast(activity, 0, intent,
                        PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
                // Trust only the framework's current permission, never broadcast extras.
                manager.requestPermission(device, grant);
                for (int i = 0; i < 150 && !cancelled && !manager.hasPermission(device); i++) {
                    Thread.sleep(200);
                }
                if (!manager.hasPermission(device)) { status = "denied"; return; }
            }
            if (cancelled) return;
            stage = "open";
            UsbDeviceConnection connection = manager.openDevice(device);
            if (connection == null) { status = "open_failed"; return; }
            MtpDevice mtp = new MtpDevice(device);
            try {
                if (!mtp.open(connection)) { status = "open_failed"; return; }
                status = "baseline";
                stage = "storage";
                int[] cards = cards(mtp);
                stage = "baseline";
                int[] baseline = snapshot(mtp, cards);
                indexed = baseline.length;
                CameraHandles queue = new CameraHandles(baseline);
                stage = "poll";
                status = "ready";
                int scanFailures = 0;
                while (!cancelled) {
                    Thread.sleep(1700);
                    if (!manager.getDeviceList().containsKey(device.getDeviceName())) {
                        status = "disconnected";
                        return;
                    }
                    boolean retry = false;
                    int[] handles;
                    try {
                        stage = "storage";
                        if (!Arrays.equals(cards, cards(mtp))) {
                            status = "disconnected";
                            return;
                        }
                        stage = "poll";
                        handles = snapshot(mtp, cards);
                        if (indexed > 0 && handles.length == 0) throw new IOException("Empty scan");
                        scanFailures = 0;
                        indexed = handles.length;
                        scans++;
                    } catch (IOException e) {
                        // A busy card must never turn the old contents into new captures.
                        retries++;
                        if (++scanFailures >= 3) throw e;
                        status = "retry";
                        continue;
                    }
                    for (int handle : queue.poll(handles)) {
                        if (cancelled) return;
                        stage = "metadata";
                        MtpObjectInfo info = mtp.getObjectInfo(handle);
                        if (info == null) { retry = true; continue; }
                        String name = info.getName();
                        if (!CameraFile.supported(name)) { queue.done(handle); continue; }
                        long size = info.getCompressedSizeLong();
                        if (size > CameraFile.MAX) {
                            conflicts++;
                            queue.done(handle);
                            continue;
                        }
                        if (size < 256) { retry = true; continue; }
                        status = "copying";
                        stage = "transfer";
                        try {
                            if (download(mtp, handle, folder, name, size)) received++;
                            else if (!cancelled) duplicates++;
                            queue.done(handle);
                        } catch (FileAlreadyExistsException e) {
                            conflicts++;
                            queue.done(handle);
                        } catch (IOException e) {
                            retry = true;
                        }
                    }
                    if (retry) retries++;
                    else stage = "poll";
                    status = retry ? "retry" : conflicts == 0 ? "ready" : "conflict";
                }
            } finally {
                // open() takes ownership, including closing the connection on failure.
                mtp.close();
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        } catch (SecurityException e) {
            status = "denied";
        } catch (IOException | RuntimeException e) {
            status = "disconnected";
        } finally {
            synchronized (this) {
                if (cancelled) status = "idle";
                worker = null;
            }
        }
    }

    // getObjectHandles(storage, 0, 0) includes all formats and all parents.
    // Never treat an unavailable card or a partial scan as a successful empty list.
    private static int[] cards(MtpDevice mtp) throws IOException {
        int[] ids = mtp.getStorageIds();
        if (ids == null || ids.length == 0) throw new IOException("No card");
        Arrays.sort(ids);
        return ids;
    }

    private static int[] snapshot(MtpDevice mtp, int[] ids) throws IOException {
        List<int[]> chunks = new ArrayList<>();
        int count = 0;
        for (int id : ids) {
            int[] handles = mtp.getObjectHandles(id, 0, 0);
            if (handles == null) throw new IOException("Card unavailable");
            count = Math.addExact(count, handles.length);
            chunks.add(handles);
        }
        if (chunks.size() == 1) return chunks.get(0);
        int[] all = new int[count];
        int offset = 0;
        for (int[] chunk : chunks) {
            System.arraycopy(chunk, 0, all, offset, chunk.length);
            offset += chunk.length;
        }
        return all;
    }

    private boolean download(MtpDevice mtp, int handle, File folder, String name, long size)
            throws IOException {
        File staged = File.createTempFile(".lukon-usb-", ".part", folder);
        try {
            try (ParcelFileDescriptor fd = ParcelFileDescriptor.open(staged,
                    ParcelFileDescriptor.MODE_READ_WRITE | ParcelFileDescriptor.MODE_TRUNCATE)) {
                if (!mtp.importFile(handle, fd)) throw new IOException("MTP read incomplete");
            }
            if (cancelled) return false;
            return CameraFile.publish(staged, folder, name, size);
        } finally {
            if (staged.exists()) staged.delete();
        }
    }
}
