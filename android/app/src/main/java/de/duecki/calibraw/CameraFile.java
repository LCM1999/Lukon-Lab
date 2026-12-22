package de.duecki.calibraw;

import java.io.File;
import java.io.IOException;
import java.io.RandomAccessFile;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.util.Arrays;
import java.util.Locale;

/** Only completed photos enter the app-owned gallery. */
final class CameraFile {
    static final long MAX = 256L * 1024 * 1024;

    private CameraFile() {}

    static boolean supported(String name) {
        return name != null && name.matches("(?i)[a-z0-9_-]{1,120}\\.(jpe?g|nef|rw2)");
    }

    static boolean publish(File staged, File folder, String name, long size) throws IOException {
        if (!supported(name) || size < 256 || size > MAX || staged.length() != size) {
            throw new IOException("Incomplete photo");
        }
        try (RandomAccessFile file = new RandomAccessFile(staged, "rw")) {
            int magic = file.readInt();
            String lower = name.toLowerCase(Locale.ROOT);
            file.seek(size - 2);
            boolean valid = lower.endsWith(".nef") ? magic == 0x49492a00 || magic == 0x4d4d002a
                    : lower.endsWith(".rw2") ? magic == 0x49495500
                    : (magic >>> 8) == 0xffd8ff && file.readUnsignedShort() == 0xffd9;
            if (!valid) throw new IOException("Unexpected photo signature");
            file.getFD().sync();
        }
        File dest = new File(folder, name);
        if (Files.exists(dest.toPath(), LinkOption.NOFOLLOW_LINKS)) {
            if (Files.isRegularFile(dest.toPath(), LinkOption.NOFOLLOW_LINKS)
                    && dest.length() == size && same(staged, dest, size)) return false;
            throw new java.nio.file.FileAlreadyExistsException(name);
        }
        Files.move(staged.toPath(), dest.toPath());
        return true;
    }

    private static boolean same(File a, File b, long size) throws IOException {
        try (RandomAccessFile one = new RandomAccessFile(a, "r");
             RandomAccessFile two = new RandomAccessFile(b, "r")) {
            byte[] x = new byte[65536];
            byte[] y = new byte[x.length];
            while (size > 0) {
                int n = (int) Math.min(size, x.length);
                one.readFully(x, 0, n);
                two.readFully(y, 0, n);
                if (!Arrays.equals(x, y)) return false;
                size -= n;
            }
            return true;
        }
    }
}
