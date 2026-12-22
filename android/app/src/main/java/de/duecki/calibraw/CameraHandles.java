package de.duecki.calibraw;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;

/** Single MTP worker. Only complete snapshots may advance the camera baseline. */
final class CameraHandles {
    private static final int LIMIT = 16;
    private final Set<Integer> seen = new HashSet<>();
    private final LinkedHashSet<Integer> pending = new LinkedHashSet<>();

    CameraHandles(int[] baseline) {
        for (int handle : baseline) {
            if (handle != 0) seen.add(handle);
        }
    }

    List<Integer> poll(int[] handles) {
        Set<Integer> present = new HashSet<>();
        for (int h : handles) {
            if (h != 0) present.add(h);
        }
        seen.retainAll(present);
        pending.retainAll(present);
        present.removeAll(seen);

        List<Integer> fresh = new ArrayList<>();
        for (int h : handles) {
            if (present.remove(h)) fresh.add(h);
            if (fresh.size() == LIMIT) break;
        }

        // Reserve half the batch for fresh captures, lending any unused slots
        // to the other queue. Rotate failures so one bad object cannot starve a burst.
        int retries = Math.min(pending.size(), Math.max(LIMIT / 2, LIMIT - fresh.size()));
        Set<Integer> chosen = new LinkedHashSet<>();
        for (int h : pending) {
            if (chosen.size() == retries) break;
            chosen.add(h);
        }
        pending.removeAll(chosen);
        for (int h : fresh) {
            if (chosen.size() == LIMIT) break;
            seen.add(h);
            chosen.add(h);
        }
        pending.addAll(chosen);
        List<Integer> result = new ArrayList<>();
        for (int h : handles) {
            if (chosen.remove(h)) result.add(h);
            if (chosen.isEmpty()) break;
        }
        return result;
    }

    // Only for the last poll, on success or deliberate skip. Otherwise retry.
    void done(int handle) {
        pending.remove(handle);
    }
}
